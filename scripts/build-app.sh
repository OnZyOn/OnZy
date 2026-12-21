#!/bin/zsh
set -euo pipefail
cd "${0:A:h}/.."
export PATH="$HOME/.cargo/bin:/opt/homebrew/opt/rustup/bin:$PATH"
: "${RUSTFLAGS:=}"
export CARGO_ENCODED_RUSTFLAGS="${CARGO_ENCODED_RUSTFLAGS:-${RUSTFLAGS// /$'\x1f'}}"
[[ -z "$CARGO_ENCODED_RUSTFLAGS" ]] || CARGO_ENCODED_RUSTFLAGS+=$'\x1f'
CARGO_ENCODED_RUSTFLAGS+="--remap-path-prefix=$HOME=/build/home"$'\x1f'"--remap-path-prefix=$PWD=/build/onzy"
version=$(sed -n 's/^version = "\([^"]*\)"$/\1/p' Cargo.toml)
[[ "$version" =~ '^[0-9]+\.[0-9]+\.[0-9]+$' ]]
features=()
regions=(en cs)
if [[ "${ONZY_PREVIEW_LANGUAGES:-}" == 1 ]]; then
    features=(--features preview-languages)
    regions+=(de es fr)
fi
cargo build --release --locked "${features[@]}"
cargo build --manifest-path media/Cargo.toml --release --locked
if [[ -n "${ONZY_SANDBOX:-}" && -z "${ONZY_OUTPUT:-}" ]]; then
    ONZY_OUTPUT=$(mktemp -d "${TMPDIR:-/private/tmp}/onzy05-output.XXXXXXXX")
fi
out="${ONZY_OUTPUT:-$HOME/Library/Caches/onzy-05-build}"
mkdir -p "$out"
if [[ -e "$out/OnZy $version.app" ]]; then out=$(mktemp -d "$out/build-XXXXXX"); fi
app="$out/OnZy $version.app"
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
cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>CFBundleName</key><string>OnZy $version</string>
<key>CFBundleDisplayName</key><string>OnZy $version</string>
<key>CFBundleIdentifier</key><string>local.onzy.app.v04</string>
<key>CFBundleExecutable</key><string>OnZy</string>
<key>CFBundleIconFile</key><string>OnZy.icns</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>$version</string>
<key>CFBundleVersion</key><string>$version</string>
<key>CFBundleDevelopmentRegion</key><string>en</string>
<key>LSMinimumSystemVersion</key><string>26.0</string>
<key>NSAppleEventsUsageDescription</key><string>With your permission, OnZy reads data from the selected app.</string>
<key>NSCalendarsFullAccessUsageDescription</key><string>OnZy displays events for the next seven days.</string>
<key>NSRemindersFullAccessUsageDescription</key><string>OnZy displays your incomplete reminders.</string>
<key>NSMicrophoneUsageDescription</key><string>OnZy listens only when you tap the microphone or circle to dictate a prompt.</string>
<key>NSSpeechRecognitionUsageDescription</key><string>OnZy converts speech to text. If on-device transcription is unavailable, OnZy asks before using Apple’s servers.</string>
<key>LSApplicationCategoryType</key><string>public.app-category.productivity</string>
<key>NSLocalNetworkUsageDescription</key><string>When you enable phone control, OnZy connects to your phone over your local network.</string>
<key>NSAppTransportSecurity</key><dict><key>NSAllowsArbitraryLoadsInWebContent</key><true/></dict>
<key>NSHighResolutionCapable</key><true/>
</dict></plist>
PLIST
for region in "${regions[@]}"; do
    strings="Resources/$region.lproj/InfoPlist.strings"
    plutil -lint "$strings"
    mkdir -p "$app/Contents/Resources/$region.lproj"
    cp -X "$strings" "$app/Contents/Resources/$region.lproj/"
done
python3 scripts/check-history.py "$app"
plutil -lint "$app/Contents/Info.plist"
codesign --force --sign - "$app/Contents/MacOS/onzy_media.so"
codesign --force --sign - "$app"
codesign --verify --deep --strict "$app"
if [[ -z "${ONZY_OUTPUT:-}" ]]; then
    mkdir -p dist
    stage=$(mktemp -d "${TMPDIR:-/private/tmp}/onzy05-dist.XXXXXXXX")
    ditto -c -k --keepParent --norsrc "$app" "$stage/OnZy-$version.zip"
    mv "$stage/OnZy-$version.zip" dist/OnZy-$version.zip
fi
echo "Hotovo: $app"
