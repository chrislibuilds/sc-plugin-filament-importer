#!/bin/sh
# Build the component in Docker and assemble dist/filament-library{,.zip}.
set -eu
root=$(cd "$(dirname "$0")" && pwd)
"$root/build.sh" sh -c '
set -eu
cargo build --release --target wasm32-unknown-unknown -p filament-library
rm -rf dist/filament-library dist/filament-library.zip
mkdir -p dist/filament-library
cp -R plugin/plugin.json plugin/layouts plugin/tests dist/filament-library/
wasm-tools component new "$CARGO_TARGET_DIR/wasm32-unknown-unknown/release/filament_library.wasm" \
  -o dist/filament-library/filament-library.wasm
# The container runs as root; on Linux, give dist/ back to the owner of the checkout.
chown -R "$(stat -c %u:%g /work)" dist
'
# The zip leaves the tests out. macOS has zip; the build image does not.
(cd "$root/dist/filament-library" && zip -qrX ../filament-library.zip plugin.json filament-library.wasm layouts)
echo "$root/dist/filament-library.zip"
