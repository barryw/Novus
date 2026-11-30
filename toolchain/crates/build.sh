#!/bin/sh
# Build an AmigaOS project with packaged Novus Rust and LLVM tools.
set -eu
cd "$(dirname "$0")"

case "${1:-}" in
    --library|--device|--boopsi|--datatype|--rom)
        kind=${1#--}
        shift
        exec python3 ../build-resident-llvm.py "$kind" "${1:?package name required}"
        ;;
    --workbench|--commodity|--handler)
        kind=${1#--}
        shift
        ;;
    *) kind=cli ;;
esac

exec python3 ../build-executable-llvm.py "$kind" "${1:?package name required}"
