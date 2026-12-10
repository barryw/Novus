#!/bin/sh
# Runs the public Z-machine conformance stories on the host build.
# Put czech.z5 and praxix.z5 (IF Archive, infocom/interpreters/tools) in stories/;
# builds of them for other versions (inform -v3, -v4, -v7, -v8) as czech.z3 and
# so on are run too.
set -e
cd "$(dirname "$0")"
cargo build --release --target "$(rustc -vV | sed -n 's/^host: //p')"
bin=$(ls target/*/release/zmachine | grep -v m68020 | head -1)

for story in stories/czech.z?; do
    out=$("$bin" "$story" < /dev/null)
    echo "$out" | grep -q 'Failed: 0,' || { echo "$story: FAIL"; echo "$out" | tail -5; exit 1; }
    echo "$story: $(echo "$out" | grep 'Passed:')"
done

for story in stories/praxix.z?; do
    out=$(printf 'all\nquit\n' | "$bin" "$story")
    echo "$out" | grep -q 'All tests passed' || { echo "$story: FAIL"; echo "$out" | grep -i fail; exit 1; }
    echo "$story: All tests passed."
done
