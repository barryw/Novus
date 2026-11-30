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
rustup run nightly-2026-11-20 cargo test --doc \
    -p amiga -p amiga-sys -p amiga-core -p amiga-reaction -p amiga-commodities -p amiga-handler \
    -p amiga-blockdev -p amiga-mount -p amiga-runtime -p amiga-resident -p amiga-fileops -p amiga-qoi
(cd .. && for package in amiga-rdb amiga-hunk; do
    env -u RUSTDOC rustup run nightly-2026-11-20 cargo test \
        --manifest-path "crates/$package/Cargo.toml" --doc
done)
echo "Crate docs: $(pwd)/target/m68020-unknown-amigaos/doc/amiga/index.html"
