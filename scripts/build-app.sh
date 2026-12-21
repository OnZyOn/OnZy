#!/bin/zsh
set -euo pipefail
cd "${0:A:h}/.."
export PATH="$HOME/.cargo/bin:/opt/homebrew/opt/rustup/bin:$PATH"
: "${RUSTFLAGS:=}"
export CARGO_ENCODED_RUSTFLAGS="${CARGO_ENCODED_RUSTFLAGS:-${RUSTFLAGS// /$'\x1f'}}"
[[ -z "$CARGO_ENCODED_RUSTFLAGS" ]] || CARGO_ENCODED_RUSTFLAGS+=$'\x1f'
CARGO_ENCODED_RUSTFLAGS+="--remap-path-prefix=$HOME=/build/home"$'\x1f'"--remap-path-prefix=$PWD=/build/onzy"
cargo build --release --locked
cargo build --manifest-path media/Cargo.toml --release --locked
if [[ -n "${ONZY_SANDBOX:-}" && -z "${ONZY_OUTPUT:-}" ]]; then
    ONZY_OUTPUT=$(mktemp -d "${TMPDIR:-/private/tmp}/onzy05-output.XXXXXXXX")
fi
out="${ONZY_OUTPUT:-$HOME/Library/Caches/onzy-05-build}"
mkdir -p "$out"
if [[ -e "$out/OnZy 0.6.2.app" ]]; then out=$(mktemp -d "$out/build-XXXXXX"); fi
app="$out/OnZy 0.6.2.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp -X "${CARGO_TARGET_DIR:-target}/release/onzy" "$app/Contents/MacOS/OnZy"
cp -X "${CARGO_TARGET_DIR:-media/target}/release/libonzy_media.dylib" "$app/Contents/MacOS/onzy_media.so"
install_name_tool -id @rpath/onzy_media.so "$app/Contents/MacOS/onzy_media.so"
for binary in "$app/Contents/MacOS/"{OnZy,onzy_media.so}; do
    if LC_ALL=C grep -aFq -e "$HOME/" -e "$PWD/" -e '/Users/' "$binary"; then
        echo "V programu zůstala osobní cesta." >&2
        exit 1
    fi
done
ln -s OnZy "$app/Contents/MacOS/onzy-cli"
cp -X Resources/{OnZy.icns,OnZy-logo.png,bic.wav} LICENCE-RUST.txt LICENCE-TRETICH-STRAN.md LOCAL.md MIGRACE.md "$app/Contents/Resources/"
rust_notice="$(rustc --print sysroot)/share/doc/rust/COPYRIGHT-library.html"
if [[ -f "$rust_notice" ]]; then
    cp -X "$rust_notice" "$app/Contents/Resources/"
elif [[ -n "${ONZY_DISTRIBUTION:-}" ]]; then
    echo "Chybí licence standardní knihovny. Spusťte rustup component add rust-docs." >&2
    exit 1
fi
cat > "$app/Contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>CFBundleName</key><string>OnZy 0.6.2</string>
<key>CFBundleDisplayName</key><string>OnZy 0.6.2</string>
<key>CFBundleIdentifier</key><string>local.onzy.app.v04</string>
<key>CFBundleExecutable</key><string>OnZy</string>
<key>CFBundleIconFile</key><string>OnZy.icns</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>0.6.2</string>
<key>CFBundleVersion</key><string>4</string>
<key>CFBundleDevelopmentRegion</key><string>cs</string>
<key>LSMinimumSystemVersion</key><string>26.0</string>
<key>NSAppleEventsUsageDescription</key><string>Po schválení načte OnZy údaje z vybrané aplikace.</string>
<key>NSCalendarsFullAccessUsageDescription</key><string>Zobrazí události na příštích sedm dní.</string>
<key>NSRemindersFullAccessUsageDescription</key><string>Zobrazí nesplněné připomínky.</string>
<key>NSMicrophoneUsageDescription</key><string>OnZy poslouchá, jen když klepnete na mikrofon nebo kolo, a řeč přepíše na text.</string>
<key>NSSpeechRecognitionUsageDescription</key><string>OnZy přepisuje vaše zadání z řeči na text. Když místní čeština není dostupná, OnZy si vyžádá souhlas s přepisem přes Apple.</string>
<key>LSApplicationCategoryType</key><string>public.app-category.productivity</string>
<key>NSLocalNetworkUsageDescription</key><string>Po zapnutí ovládání z telefonu umožní spojení ve vaší místní síti.</string>
<key>NSAppTransportSecurity</key><dict><key>NSAllowsArbitraryLoadsInWebContent</key><true/></dict>
<key>NSHighResolutionCapable</key><true/>
</dict></plist>
PLIST
version=$(sed -n 's/^version = "\([^"]*\)"$/\1/p' Cargo.toml)
[[ -n "$version" ]]
plutil -replace CFBundleShortVersionString -string "$version" "$app/Contents/Info.plist"
plutil -replace CFBundleVersion -string "$version" "$app/Contents/Info.plist"
python3 scripts/check-history.py "$app"
plutil -lint "$app/Contents/Info.plist"
codesign --force --sign - "$app/Contents/MacOS/onzy_media.so"
codesign --force --sign - "$app"
codesign --verify --deep --strict "$app"
if [[ -z "${ONZY_OUTPUT:-}" ]]; then
    mkdir -p dist
    stage=$(mktemp -d "${TMPDIR:-/private/tmp}/onzy05-dist.XXXXXXXX")
    ditto -c -k --keepParent --norsrc "$app" "$stage/OnZy-0.6.2.zip"
    mv "$stage/OnZy-0.6.2.zip" dist/OnZy-0.6.2.zip
fi
echo "Hotovo: $app"
