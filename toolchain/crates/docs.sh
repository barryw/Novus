#!/bin/sh
# Build rustdoc for this Rust fork, then document every public Amiga crate API.
set -eu
cd "$(dirname "$0")"
: "${AMIGA_NDK:?set AMIGA_NDK to your NDK 3.2R4 directory}"

rust_root=$(cd ../toolchain/rust && pwd)
(cd "$rust_root" && ./x build library/std library/proc_macro rustdoc)
export RUSTDOC="$rust_root/build/host/stage1/bin/rustdoc"
export RUSTDOCFLAGS='-D missing_docs -D rustdoc::broken_intra_doc_links'
rustup run nightly-2026-11-20 cargo doc --workspace --no-deps --lib
rustup run nightly-2026-11-20 cargo test --doc -p amiga -p amiga-sys -p amiga-core \
    -- --skip src/rdb/ --skip src/hunk/
# The rdb and hunk examples run, so they are tested on the host.
(cd .. && env -u RUSTDOC rustup run nightly-2026-11-20 cargo test \
    --manifest-path crates/amiga-core/Cargo.toml --doc -- src/rdb/ src/hunk/)
echo "Crate docs: $(pwd)/target/m68020-unknown-amigaos/doc/amiga/index.html"
