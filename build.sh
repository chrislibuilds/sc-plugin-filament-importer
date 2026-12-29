#!/bin/sh
# Run a command inside the build container: ./build.sh cargo test
# Nothing but Docker is needed on the host.
set -eu
root=$(cd "$(dirname "$0")" && pwd)
image=sc-filament-build
docker build -q -t "$image" "$root/docker" >/dev/null
exec docker run --rm \
  -v "$root:/work" \
  -v sc-filament-cargo:/usr/local/cargo/registry \
  -v sc-filament-target:/target \
  -e CARGO_TARGET_DIR=/target \
  "$image" "$@"
