#!/bin/sh
# Download the filament catalog into dist/catalog/catalog.tsv: ./sync.sh [--force]
# --out takes a path inside the repo (only the repo is mounted in the container).
set -eu
root=$(cd "$(dirname "$0")" && pwd)
exec "$root/build.sh" cargo run --release -q -p filament-sync -- "$@"
