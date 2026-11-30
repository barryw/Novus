#!/bin/sh
# Compile generated project types; runtime protocols run in run-fsuae.sh.
set -eu
cd "$(dirname "$0")/../.."

cli="fixture-cli-$$"
workbench="fixture-workbench-$$"
commodity="fixture-commodity-$$"
library="fixture-library-$$"
device="fixture-device-$$"
handler="fixture-handler-$$"
boopsi="fixture-boopsi-$$"
datatype="fixture-datatype-$$"
rom="fixture-rom-$$"
lock_backup=$(mktemp)
cp crates/Cargo.lock "$lock_backup"
python3 crates/tests/test-datatype-descriptor.py
cleanup() {
    if [ -n "${rom_image:-}" ]; then rm -f "$rom_image"; fi
    rm -rf "crates/projects/$cli" "crates/projects/$workbench" "crates/projects/$commodity" \
        "crates/projects/$library" "crates/projects/$device" "crates/projects/$handler" \
        "crates/projects/$boopsi" "crates/projects/$datatype" "crates/projects/$rom"
    # shortcut: fixture runs assume no concurrent edits to Cargo.lock.
    if [ -f "$lock_backup" ]; then
        cp "$lock_backup" crates/Cargo.lock
        rm -f "$lock_backup"
    fi
}
trap cleanup EXIT INT TERM

sh ./new-project.sh cli "$cli" >/dev/null
sh ./new-project.sh workbench "$workbench" >/dev/null
sh ./new-project.sh commodity "$commodity" >/dev/null
sh ./new-project.sh library "$library" >/dev/null
sh ./new-project.sh device "$device" >/dev/null
sh ./new-project.sh handler "$handler" >/dev/null
sh ./new-project.sh boopsi "$boopsi" >/dev/null
sh ./new-project.sh datatype "$datatype" >/dev/null
sh ./new-project.sh rom "$rom" >/dev/null
sed -e 's/Rust stub/custom fixture/' \
    -e 's/module_value,-1/module_value,module_add,-1/' \
    crates/resident/library.s > "crates/projects/$library/resident.s"
cat >> "crates/projects/$library/resident.s" <<'EOF'
    xref rust_library_add
module_add:
    move.l d1,-(sp)
    move.l d0,-(sp)
    jsr rust_library_add
    addq.l #8,sp
    rts
EOF
cat >> "crates/projects/$library/src/lib.rs" <<'EOF'
/// Extra fixture vector at LVO -36.
#[unsafe(no_mangle)]
pub extern "C" fn rust_library_add(a: u32, b: u32) -> u32 { a + b }
EOF
for project in "$library" "$device" "$boopsi" "$datatype"; do
    source="crates/projects/$project/src/lib.rs"
    sed '/^    \/\*$/d; /^    \*\/$/d' "$source" > "$source.enabled"
    mv "$source.enabled" "$source"
done
grep -q "^name = \"$cli\"$" "crates/projects/$cli/Cargo.toml"
grep -q "^name = \"$workbench\"$" "crates/projects/$workbench/Cargo.toml"
grep -q "^name = \"$commodity\"$" "crates/projects/$commodity/Cargo.toml"
grep -q "^name = \"$library\"$" "crates/projects/$library/Cargo.toml"
grep -q "^name = \"$device\"$" "crates/projects/$device/Cargo.toml"
grep -q "^name = \"$handler\"$" "crates/projects/$handler/Cargo.toml"
grep -q "^name = \"$boopsi\"$" "crates/projects/$boopsi/Cargo.toml"
grep -q "^name = \"$datatype\"$" "crates/projects/$datatype/Cargo.toml"
grep -q "^name = \"$rom\"$" "crates/projects/$rom/Cargo.toml"
for project in "$cli" "$workbench" "$commodity" "$library" "$device" "$handler" "$boopsi" "$datatype" "$rom"; do
    test -s "crates/projects/$project/README.md"
    grep -q "$project" "crates/projects/$project/README.md"
    if grep -q '{{PROJECT_NAME}}' "crates/projects/$project/README.md"; then
        echo "FAIL unreplaced project name in $project README" >&2
        exit 1
    fi
done
if sh ./new-project.sh cli "$cli" >/dev/null 2>&1; then
    echo "FAIL duplicate project name accepted" >&2
    exit 1
fi
if sh ./new-project.sh cli '../bad' >/dev/null 2>&1; then
    echo "FAIL invalid project name accepted" >&2
    exit 1
fi
(cd crates && ./build.sh "$cli" >/dev/null)
(cd crates && ./build.sh --workbench "$workbench" >/dev/null)
(cd crates && ./build.sh --workbench "$commodity" >/dev/null)
(cd crates && ./build.sh --library "$library" >/dev/null)
(cd crates && ./build.sh --device "$device" >/dev/null)
(cd crates && ./build.sh --handler "$handler" >/dev/null)
(cd crates && ./build.sh --boopsi "$boopsi" >/dev/null)
(cd crates && ./build.sh --datatype "$datatype" >/dev/null)
(cd crates && ./build.sh --rom "$rom" >/dev/null)
test -s "crates/target/m68020-unknown-amigaos/release/$cli"
test -s "crates/target/m68020-unknown-amigaos/release/$workbench"
test -s "crates/target/m68020-unknown-amigaos/release/$workbench.info"
test -s "crates/target/m68020-unknown-amigaos/release/$commodity"
test -s "crates/target/m68020-unknown-amigaos/release/$commodity.info"
test -s "crates/target/m68020-unknown-amigaos/release/$library.library"
grep -aq 'custom fixture' "crates/target/m68020-unknown-amigaos/release/$library.library"
test -s "crates/target/m68020-unknown-amigaos/release/$device.device"
test -s "crates/target/m68020-unknown-amigaos/release/$handler.handler"
test -s "crates/target/m68020-unknown-amigaos/release/$boopsi.class"
test -s "crates/target/m68020-unknown-amigaos/release/$datatype.datatype"
test -s "crates/target/m68020-unknown-amigaos/release/$datatype.dtyp"
test -s "crates/target/m68020-unknown-amigaos/release/$rom.rommod"
if command -v romtool >/dev/null 2>&1; then
    rom_image=$(mktemp)
    romtool build -t ext -s 512 -o "$rom_image" \
        "crates/target/m68020-unknown-amigaos/release/$rom.rommod"
    romtool scan -b e00000 "$rom_image" | grep -q "NT_RESOURCE.*$rom.resource"
fi
if [ "${PROJECT_SCAFFOLD_FS_UAE:-}" = 1 ]; then
    CLI_ARTIFACT="target/m68020-unknown-amigaos/release/$cli" \
    WORKBENCH_ARTIFACT="target/m68020-unknown-amigaos/release/$workbench" \
    HANDLER_ARTIFACT="target/m68020-unknown-amigaos/release/$handler.handler" \
    RESIDENT_LIBRARY_ARTIFACT="target/m68020-unknown-amigaos/release/$library.library" \
    RESIDENT_DEVICE_ARTIFACT="target/m68020-unknown-amigaos/release/$device.device" \
    BOOPSI_ARTIFACT="target/m68020-unknown-amigaos/release/$boopsi.class" \
    ROM_ARTIFACT="target/m68020-unknown-amigaos/release/$rom.rommod" \
    RESIDENT_EXTRA_VECTOR=1 sh crates/tests/run-fsuae.sh
    if [ -n "${AMIGA_OS_ROOT:-}" ]; then
        COMMODITY_ARTIFACT="target/m68020-unknown-amigaos/release/$commodity" \
        WORKBENCH_ARTIFACT="target/m68020-unknown-amigaos/release/$workbench" \
        REACTION_MODE=commodity sh crates/tests/run-reaction-fsuae.sh
        DATATYPE_ARTIFACT="target/m68020-unknown-amigaos/release/$datatype.datatype" \
        REACTION_MODE=datatype sh crates/tests/run-reaction-fsuae.sh
    fi
fi
source="crates/projects/$rom/src/lib.rs"
sed '/^    \/\*$/d; /^    \*\/$/d' "$source" > "$source.enabled"
mv "$source.enabled" "$source"
(cd crates && ./build.sh --rom "$rom" >/dev/null)
echo "PASS CLI, Workbench, Commodity, Library, Device, Handler, BOOPSI, Datatype, and ROM project scaffolds"
