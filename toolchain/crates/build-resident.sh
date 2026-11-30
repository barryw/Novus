#!/bin/sh
# Build a resident project with packaged Novus Rust and LLVM tools.
set -eu
cd "$(dirname "$0")"
exec python3 ../build-resident-llvm.py "${1:?resident kind required}" "${2:?package name required}"
