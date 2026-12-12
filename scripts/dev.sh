#!/bin/bash
# The fast lane: rebuild this checkout at the `fast` profile and replace
# /Applications/VoiceBuddy.app with it, keeping its identity, permissions and
# data, then reopen it. The first run builds the dependencies once; later runs
# rebuild only this crate. Releases use scripts/install-app.sh.
set -euo pipefail
root=$(CDPATH= cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)
HEX_CARGO_PROFILE=fast exec "$root/scripts/install-app.sh" --local "$@"
