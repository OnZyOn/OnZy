#!/bin/zsh
# Builds OnZy.app. Needs only the Command Line Tools.
# The app is put together outside Documents, where macOS adds file marks that codesign refuses.
set -euo pipefail
cd "${0:A:h}/.."
# Started by OnZy's agent: already confined, so SwiftPM must not add its own sandbox, and only the temporary folder is writable.
nested=()
if [[ -n "${ONZY_SANDBOX:-}" ]]; then
    nested=(--disable-sandbox)
    : ${ONZY_BUILD:=${TMPDIR:-/private/tmp/}onzy-03-agent-build}
fi
build=${ONZY_BUILD:-$HOME/Library/Caches/onzy-03-build}
swift build $nested -c release --product OnZy --scratch-path "$build"
output=${ONZY_OUTPUT:-$build}
mkdir -p "$output"
if [[ -e "$output/OnZy 0.3.app" || -L "$output/OnZy 0.3.app" ]]; then
    output=$(mktemp -d "$output/Build-XXXXXXXX")
fi
app="$output/OnZy 0.3.app"
mkdir "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp Resources/OnZy.icns Resources/OnZy-logo.png Resources/bic.wav LICENCE-TRETICH-STRAN.md "$app/Contents/Resources/"
cp "$(swift build $nested -c release --show-bin-path --scratch-path "$build")/OnZy" "$app/Contents/MacOS/"
cat > "$app/Contents/Info.plist" <<'P'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleName</key><string>OnZy 0.3</string>
<key>CFBundleDisplayName</key><string>OnZy 0.3</string>
<key>CFBundleIdentifier</key><string>local.onzy.app.v03</string>
<key>CFBundleExecutable</key><string>OnZy</string>
<key>CFBundleIconFile</key><string>OnZy</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>0.3</string>
<key>CFBundleVersion</key><string>1</string>
<key>CFBundleDevelopmentRegion</key><string>cs</string>
<key>LSMinimumSystemVersion</key><string>26.0</string>
<key>NSAppleEventsUsageDescription</key><string>Po schválení načte OnZy údaje z vybrané aplikace.</string>
<key>NSCalendarsFullAccessUsageDescription</key><string>Zobrazí události na příštích sedm dní.</string>
<key>NSRemindersFullAccessUsageDescription</key><string>Zobrazí nesplněné připomínky.</string>
<key>NSMicrophoneUsageDescription</key><string>OnZy poslouchá, jen když klepnete na mikrofon nebo kolo, a řeč přepíše na text.</string>
<key>NSSpeechRecognitionUsageDescription</key><string>OnZy přepisuje vaše zadání z řeči na text. Dokud není v Macu stažená čeština, pomáhají s tím servery Applu.</string>
<key>LSApplicationCategoryType</key><string>public.app-category.productivity</string>
<key>NSHighResolutionCapable</key><true/>
<key>NSAppTransportSecurity</key><dict><key>NSAllowsArbitraryLoadsInWebContent</key><true/></dict>
</dict></plist>
P
codesign --force --sign - "$app"
codesign --verify --deep --strict "$app"
echo "Hotovo: $app"
