#!/bin/zsh
# Builds OnZy.app. Needs only the Command Line Tools.
# The app is put together outside Documents, where macOS adds file marks that codesign refuses.
set -euo pipefail
cd "${0:A:h}/.."
build=${ONZY_BUILD:-$HOME/Library/Caches/onzy-build-0.1}
swift build -c release --product OnZy --scratch-path "$build"
app="$build/OnZy 0.1.app"
rm -rf "$app" && mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp Resources/OnZy.icns Resources/bic.wav LICENCE-TRETICH-STRAN.md "$app/Contents/Resources/"
cp "$(swift build -c release --show-bin-path --scratch-path "$build")/OnZy" "$app/Contents/MacOS/"
cat > "$app/Contents/Info.plist" <<'P'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleName</key><string>OnZy 0.1</string>
<key>CFBundleDisplayName</key><string>OnZy 0.1</string>
<key>CFBundleIdentifier</key><string>local.onzy.app.v01</string>
<key>CFBundleExecutable</key><string>OnZy</string>
<key>CFBundleIconFile</key><string>OnZy</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>0.1.0</string>
<key>CFBundleVersion</key><string>1</string>
<key>CFBundleDevelopmentRegion</key><string>cs</string>
<key>LSMinimumSystemVersion</key><string>26.0</string>
<key>NSMicrophoneUsageDescription</key><string>OnZy poslouchá, jen když klepnete na kolo, a řeč přepíše na text.</string>
<key>NSSpeechRecognitionUsageDescription</key><string>OnZy přepisuje vaše zadání z řeči na text. Dokud není v Macu stažená čeština, pomáhají s tím servery Applu.</string>
<key>LSApplicationCategoryType</key><string>public.app-category.productivity</string>
<key>NSHighResolutionCapable</key><true/>
<key>NSAppTransportSecurity</key><dict><key>NSAllowsArbitraryLoadsInWebContent</key><true/></dict>
</dict></plist>
P
codesign --force --sign - "$app"
echo "Hotovo: $app"
