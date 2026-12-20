#!/bin/zsh
# The Command Line Tools keep the Swift Testing macros outside the default plugin path.
set -euo pipefail
cd "${0:A:h}/.."
plugins=/Library/Developer/CommandLineTools/usr/lib/swift/host/plugins/testing
swift test --scratch-path "${ONZY_BUILD:-$HOME/Library/Caches/onzy-build-0.2}" -Xswiftc -plugin-path -Xswiftc "$plugins" "$@"
