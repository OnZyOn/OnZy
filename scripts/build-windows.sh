#!/bin/zsh
# Cross-build on macOS with rustup, MinGW-w64 and NSIS.
set -euo pipefail
cd "${0:A:h}/.."
export PATH="$HOME/.cargo/bin:/opt/homebrew/opt/rustup/bin:$PATH"
target=x86_64-pc-windows-gnu
export CARGO_ENCODED_RUSTFLAGS="--remap-path-prefix=$HOME=/build/home"$'\x1f'"--remap-path-prefix=$PWD=/build/onzy"$'\x1f'"-Cstrip=symbols"
mkdir -p dist
stage=$(mktemp -d "$PWD/dist/win.XXXXXXXX")
trap 'rm -rf "$stage"' EXIT
version=$(sed -n 's/^version = "\([^"]*\)"$/\1/p' Cargo.toml)
[[ "$version" =~ '^[0-9]+\.[0-9]+\.[0-9]+$' ]]
features=()
nsis_flags=("-DVERSION=$version")
if [[ "${ONZY_PREVIEW_LANGUAGES:-}" == 1 ]]; then
    features=(--features preview-languages)
    nsis_flags+=(-DPREVIEW_LANGUAGES)
fi
base=OnZy-$version-Windows-x64
bundle="$stage/$base"
mkdir "$bundle"
echo '1 ICON "Resources/OnZy.ico"' > "$stage/icon.rc"
x86_64-w64-mingw32-windres -i "$stage/icon.rc" -O coff -o "$stage/icon.o"
cargo rustc --target "$target" --release --locked --bin onzy "${features[@]}" -- -C "link-arg=$stage/icon.o"
cargo build --manifest-path media/Cargo.toml --release --locked --target "$target"
cp "${CARGO_TARGET_DIR:-target}/$target/release/onzy.exe" "$bundle/OnZy.exe"
cp "${CARGO_TARGET_DIR:-media/target}/$target/release/onzy_media.dll" "$bundle/onzy_media.pyd"
# GNU links the WebView2 loader dynamically. Use the x64 binary from the locked dependency.
loader=$(cargo metadata --locked --format-version 1 --filter-platform "$target" | python3 -c 'import json,sys,pathlib;print(next(pathlib.Path(p["manifest_path"]).parent / "x64/WebView2Loader.dll" for p in json.load(sys.stdin)["packages"] if p["name"]=="webview2-com-sys"))')
echo "8427b1fc58ec707813e5c0a51eb5d69397bb333250a7b891be4d3b123f1e0f1c  $loader" | shasum -a 256 -c -
cp "$loader" LICENCE-WINDOWS.txt LICENCE-TRETICH-STRAN.md WINDOWS.md "$(rustc --print sysroot)/share/doc/rust/COPYRIGHT-library.html" "$bundle/"
for bin in "$bundle/"{OnZy.exe,onzy_media.pyd}; do
    if LC_ALL=C grep -aFq -e "$HOME/" -e '/Users/' "$bin"; then echo "Osobní cesta v programu." >&2; exit 1; fi
done
python3 scripts/check-history.py "$bundle"
(cd "$stage" && zip -q -X -r "$base.zip" "$base")
mv "$stage/$base.zip" "dist/$base.zip"
# NSIS reads exclusively from this new staging directory.
makensis -V2 "${nsis_flags[@]}" "-DBUNDLE=$bundle" scripts/windows.nsi
(cd dist && shasum -a 256 "$base.zip" "$base-Setup.exe" > "$base.sha256")
