#!/bin/sh
# Runs the public Z-machine conformance stories on the host build.
# Put czech.z5 and praxix.z5 (IF Archive, infocom/interpreters/tools) in stories/.
set -e
cd "$(dirname "$0")"
cargo build --release --target "$(rustc -vV | sed -n 's/^host: //p')"
bin=$(ls target/*/release/zmachine | grep -v m68020 | head -1)

out=$("$bin" stories/czech.z5 < /dev/null)
echo "$out" | grep -q 'Failed: 0,' || { echo "czech: FAIL"; echo "$out" | tail -5; exit 1; }
echo "czech: $(echo "$out" | grep 'Passed:')"

out=$(printf 'all\nquit\n' | "$bin" stories/praxix.z5)
echo "$out" | grep -q 'All tests passed' || { echo "praxix: FAIL"; echo "$out" | grep -i fail; exit 1; }
echo "praxix: All tests passed."
