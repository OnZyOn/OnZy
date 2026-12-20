#!/bin/zsh
# The Command Line Tools keep the Swift Testing macros outside the default plugin path.
set -euo pipefail
cd "${0:A:h}/.."
# Started by OnZy's agent: already confined, so SwiftPM must not add its own sandbox, and only the temporary folder is writable.
nested=()
if [[ -n "${ONZY_SANDBOX:-}" ]]; then
    nested=(--disable-sandbox)
    : ${ONZY_BUILD:=${TMPDIR:-/private/tmp/}onzy-03-agent-build}
fi
plugins=/Library/Developer/CommandLineTools/usr/lib/swift/host/plugins/testing
swift test $nested --scratch-path "${ONZY_BUILD:-$HOME/Library/Caches/onzy-03-build}" -Xswiftc -plugin-path -Xswiftc "$plugins" "$@"
