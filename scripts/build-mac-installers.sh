#!/bin/zsh
# Package the same verified .app for Finder and Installer. No install scripts.
set -euo pipefail
cd "${0:A:h}/.."
version=$(sed -n 's/^version = "\([^"]*\)"$/\1/p' Cargo.toml)
[[ "$version" =~ '^[0-9]+\.[0-9]+\.[0-9]+$' ]]
base="OnZy-$version"
app="OnZy.app"
work=$(mktemp -d "${TMPDIR:-/private/tmp}/onzy-pkg.XXXXXXXX")
trap 'rm -rf "$work"' EXIT
mkdir "$work"/{payload,image,resources}
ditto -x -k "dist/$base.zip" "$work/payload"
source_root="$PWD"
cd "$work"
bundle="payload/$app"
[[ -d "$bundle" && ! -L "$bundle" ]]
python3 "$source_root"/scripts/check-history.py payload
codesign --verify --deep --strict "$bundle"
plist="$bundle/Contents/Info.plist"
[[ "$(plutil -extract CFBundleShortVersionString raw "$plist")" == "$version" ]]
min=$(plutil -extract LSMinimumSystemVersion raw "$plist")
lipo -verify_arch arm64 "$bundle/Contents/MacOS/OnZy"
pkgbuild --analyze --root payload components.plist
plutil -replace 0.BundleIsRelocatable -bool NO components.plist
plutil -replace 0.BundleOverwriteAction -string upgrade components.plist
pkgbuild --root payload --component-plist components.plist --install-location /Applications \
    --identifier local.onzy.pkg --version "$version" --ownership recommended OnZy.pkg
mkdir resources/{en,cs}.lproj
cat > resources/en.lproj/welcome.html <<HTML
<html lang="en"><head><meta charset="utf-8"></head><body style="font:14px Helvetica">
<h2>OnZy $version for Mac</h2>
<p>Requires Apple Silicon and macOS $min or later.</p>
<p>Quit any earlier version of OnZy. This build has no Developer ID signature or Apple notarization. Continue only if you trust the source.</p>
<p>Click <b>Continue</b>, then <b>Install</b> to copy OnZy into Applications. Your Mac may ask for administrator approval.</p>
<p>On first launch, choose your language before setting up models and tools.</p></body></html>
HTML
cat > resources/en.lproj/finish.html <<HTML
<html lang="en"><head><meta charset="utf-8"></head><body style="font:14px Helvetica">
<h2>Open OnZy</h2>
<p>Go to <b>Finder → Applications → OnZy</b>. Change the language anytime under <b>Settings → General → App language</b>.</p>
<p>If Apple cannot verify OnZy and you trust its source, click <b>Done</b>. In <b>System Settings → Privacy &amp; Security</b>, scroll down to OnZy, click <b>Open Anyway</b> and confirm with <b>Open</b>.</p>
<p>Stop if macOS reports malware or a damaged file.</p></body></html>
HTML
cat > resources/cs.lproj/welcome.html <<HTML
<html lang="cs"><head><meta charset="utf-8"></head><body style="font:14px Helvetica">
<h2>OnZy $version pro Mac</h2>
<p>Vyžaduje čip Apple Silicon a macOS $min nebo novější.</p>
<p>Ukončete starší verzi OnZy. Pokračujte pouze v případě, že důvěřujete zdroji balíčku. Toto vydání nemá podpis Developer ID ani notarizaci.</p>
<p>Klikněte na <b>Pokračovat</b> a poté na <b>Instalovat</b>. Instalátor zkopíruje aplikaci do složky Aplikace. Mac může vyžádat potvrzení správce.</p>
<p>Při prvním spuštění si vyberte jazyk. Potom můžete nastavit modely a nástroje.</p></body></html>
HTML
cat > resources/cs.lproj/finish.html <<HTML
<html lang="cs"><head><meta charset="utf-8"></head><body style="font:14px Helvetica">
<h2>První spuštění</h2>
<p>Ve Finderu otevřete <b>Aplikace → OnZy</b>. Jazyk lze změnit v <b>Nastavení → Obecné → Jazyk aplikace</b>.</p>
<p>Pokud Apple nemůže ověřit aplikaci a důvěřujete jejímu zdroji, klikněte na <b>Hotovo</b>. V <b>Nastavení systému → Soukromí a zabezpečení</b> sjeďte dolů a u OnZy zvolte <b>Přesto otevřít</b>. Potvrďte tlačítkem <b>Otevřít</b>.</p>
<p>Pokud Mac hlásí škodlivý kód nebo poškození souboru, dál nepokračujte.</p></body></html>
HTML
cat > distribution.xml <<XML
<installer-gui-script minSpecVersion="2">
  <title>OnZy $version</title>
  <options customize="never" require-scripts="false" hostArchitectures="arm64"/>
  <domains enable_anywhere="false" enable_currentUserHome="false" enable_localSystem="true"/>
  <volume-check><allowed-os-versions><os-version min="$min"/></allowed-os-versions></volume-check>
  <welcome file="welcome.html"/>
  <conclusion file="finish.html"/>
  <choices-outline><line choice="onzy"/></choices-outline>
  <choice id="onzy" visible="false" title="OnZy"><pkg-ref id="local.onzy.pkg"/></choice>
  <pkg-ref id="local.onzy.pkg" version="$version" onConclusion="none">OnZy.pkg</pkg-ref>
</installer-gui-script>
XML
productbuild --distribution distribution.xml --resources resources --package-path . "$base.pkg"
pkgutil --expand-full "$base.pkg" expanded
codesign --verify --deep --strict "expanded/OnZy.pkg/Payload/$app"
diff -qr "$bundle" "expanded/OnZy.pkg/Payload/$app"
ditto "$bundle" "image/$app"
ln -s /Applications image/Applications
cp "$source_root/docs/instalace-mac.html" "image/1 – Start here · Začněte zde.html"
hdiutil create -volname "OnZy $version" -srcfolder image -fs HFS+ -format UDZO "$base.dmg"
hdiutil verify -quiet "$base.dmg"
mkdir "OnZy $version"
cp "$source_root/docs/instalace-mac.html" "OnZy $version/1 – Start here · Začněte zde.html"
cp "$base.pkg" "OnZy $version/$base.pkg"
ditto -c -k --keepParent --norsrc "OnZy $version" "$base-macOS-Installer.zip"
shasum -a 256 "$base.pkg" "$base.dmg" "$base-macOS-Installer.zip" > "$base-macOS.sha256"
mv "$base.pkg" "$base.dmg" "$base-macOS-Installer.zip" "$base-macOS.sha256" "$source_root/dist/"
echo "Ověřeno: $base.pkg a $base.dmg"
