#!/bin/sh
# Document every public Amiga crate API with the Novus toolchain, then compile
# the documentation examples.
set -eu
cd "$(dirname "$0")"
: "${AMIGA_NDK:?set AMIGA_NDK to your NDK 3.2R4 directory}"

rust=$(cd ../dist/aarch64-apple-darwin/rust/bin && pwd)
export RUSTC="$rust/rustc" RUSTDOC="$rust/rustdoc"
export NOVUS_LLVM_BIN="$(cd ../dist/aarch64-apple-darwin/llvm/bin && pwd)"
export CARGO_TARGET_M68020_UNKNOWN_AMIGAOS_LINKER="$(cd .. && pwd)/amiga-link/target/aarch64-apple-darwin/release/amiga-link"
export RUSTDOCFLAGS='-D missing_docs -D rustdoc::broken_intra_doc_links'
for crate in amiga-sys amiga-core amiga; do
    "$rust/cargo" doc --no-deps --lib -p "$crate"
done
"$rust/cargo" test --doc -p amiga -p amiga-sys -p amiga-core -- --skip src/rdb/ --skip src/hunk/ --skip src/nfs/ --skip src/layout.rs
# The rdb, hunk, nfs, and layout examples run, so they are tested on the host.
(cd .. && env -u RUSTDOC -u RUSTC cargo test \
    --manifest-path crates/amiga-core/Cargo.toml --doc -- src/rdb/ src/hunk/ src/nfs/)
(cd .. && env -u RUSTDOC -u RUSTC cargo test --manifest-path crates/amiga/Cargo.toml --doc -- src/layout.rs)
echo "Crate docs: $(pwd)/target/m68020-unknown-amigaos/doc/amiga/index.html"
