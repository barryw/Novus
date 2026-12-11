#!/bin/sh
# Boots the sample and std tests on an emulated A1200.
# Requires AMIGA_NDK. Override FSUAE or KICKSTART to use different paths.
set -eu
cd "$(dirname "$0")/.."

: "${AMIGA_NDK:?set AMIGA_NDK to your NDK directory}"
fsuae=${FSUAE:-/Applications/FS-UAE.app/Contents/MacOS/fs-uae}
kickstart=${KICKSTART:-$HOME/Documents/FS-UAE/Kickstarts/kicka1200.rom}
timeout_seconds=${FSUAE_TIMEOUT:-180}
binaries=${CARGO_TARGET_DIR:-target}/m68020-unknown-amigaos/release
library_artifact=${RESIDENT_LIBRARY_ARTIFACT:-$binaries/library-stub.library}
device_artifact=${RESIDENT_DEVICE_ARTIFACT:-$binaries/device-stub.device}
boopsi_artifact=${BOOPSI_ARTIFACT:-$binaries/boopsi-stub.image}
rom_artifact=${ROM_ARTIFACT:-$binaries/rom-stub.rommod}
cli_artifact=${CLI_ARTIFACT:-$binaries/cli-stub}
workbench_artifact=${WORKBENCH_ARTIFACT:-$binaries/first-app}
handler_artifact=${HANDLER_ARTIFACT:-$binaries/handler-stub.handler}
library_name=${library_artifact##*/}
device_name=${device_artifact##*/}
boopsi_name=${boopsi_artifact##*/}
rom_name=${rom_artifact##*/}
rom_resource=${rom_name%.rommod}.resource
cli_name=${cli_artifact##*/}
workbench_name=${workbench_artifact##*/}
handler_name=${handler_artifact##*/}
resident_extra=${RESIDENT_EXTRA_VECTOR:+extra}
host=$(python3 -c 'import platform, runpy; print(runpy.run_path("../build-toolchain.py")["host_spec"](platform.system(), platform.machine())[0])')
amiga_link=../amiga-link/target/$host/release/amiga-link

for package in cli-stub first-app fsprobe stdcheck threadcheck launchprobe crashapp residentprobe handlerprobe classprobe romprobe; do
    ./build.sh "$package" >/dev/null
done
./build.sh --library library-stub >/dev/null
./build.sh --device device-stub >/dev/null
./build.sh --boopsi boopsi-stub >/dev/null
./build.sh --rom rom-stub >/dev/null
./build.sh --handler handler-stub >/dev/null
./build.sh --workbench launchapp >/dev/null

work=$(mktemp -d)
pid=
cleanup() {
    if [ -n "$pid" ]; then
        kill "$pid" 2>/dev/null || true
        wait "$pid" 2>/dev/null || true
    fi
    rm -rf "$work"
}
trap cleanup EXIT INT TERM

mkdir -p "$work/dh0/S" "$work/dh0/Libs" "$work/dh0/Devs" "$work/dh0/L" "$work/base" "$work/dh0/launch/tool" "$work/dh0/launch/project" "$work/env"
cp "$cli_artifact" "$workbench_artifact" "$binaries/fsprobe" "$binaries/stdcheck" "$binaries/threadcheck" "$binaries/launchprobe" "$work/dh0/"
cp "$binaries/residentprobe" "$work/dh0/"
cp "$binaries/handlerprobe" "$work/dh0/"
cp "$binaries/classprobe" "$binaries/romprobe" "$work/dh0/"
cp "$handler_artifact" "$work/dh0/L/$handler_name"
cp "$library_artifact" "$work/dh0/Libs/"
cp "$device_artifact" "$work/dh0/Devs/"
cp "$boopsi_artifact" "$work/dh0/Libs/"
cp "$rom_artifact" "$work/dh0/"
cp "$binaries/launchapp" "$binaries/launchapp.info" "$binaries/crashapp" "$work/dh0/launch/tool/"
printf 'beside data' > "$work/dh0/launch/tool/beside.txt"
printf 'project data' > "$work/dh0/launch/project/my note.txt"
# hostdir-kick answers FS-UAE's lost directory-drive replies (OS_DEFECTS.md); NOVUS_NO_KICK=1 leaves it out.
kick=$(python3 ../smoke/fsuae_kick.py "$work/dh0")
printf '%s%s >SYS:cli-result.txt\nresidentprobe SYS:Libs/%s SYS:Devs/%s %s >SYS:resident-result.txt\nclassprobe SYS:Libs/%s %s >SYS:class-result.txt\nromprobe SYS:%s %s >SYS:rom-result.txt\nhandlerprobe SYS:L/%s >SYS:handler-result.txt\nRun >NIL: %s\nfsprobe\nstdcheck --novus-env-shadow-check >SYS:env-shadow-result.txt\nstdcheck one "two words" >SYS:std-out.txt\nthreadcheck SYS:thread-result.txt\nlaunchprobe SYS:launch SYS:launch-result.txt\n' "${kick:+$kick
}" "$cli_name" "$library_name" "$device_name" "$resident_extra" "$boopsi_name" "$boopsi_name" "$rom_name" "$rom_resource" "$handler_name" "$workbench_name" > "$work/dh0/S/Startup-Sequence"
cat > "$work/test.fs-uae" <<EOF
[fs-uae]
base_dir = $work/base
amiga_model = A1200/020
kickstart_file = $kickstart
chip_memory = 2048
fast_memory = 8192
hard_drive_0 = $work/dh0
hard_drive_0_label = DH0
hard_drive_1 = $work/env
hard_drive_1_label = ENV
fullscreen = 0
initial_input_grab = 0
automatic_input_grab = 0
volume = 0
EOF

"$fsuae" "$work/test.fs-uae" > "$work/fsuae.log" 2>&1 &
pid=$!

elapsed=0
while [ "$elapsed" -lt "$timeout_seconds" ]; do
    if grep -qE '^(PASS|FAIL)' "$work/dh0/launch-result.txt" 2>/dev/null; then
        cat "$work/dh0/fsuae-result.txt" "$work/dh0/std-result.txt" "$work/dh0/env-shadow-result.txt" "$work/dh0/thread-result.txt" "$work/dh0/launch-result.txt" "$work/dh0/handler-result.txt" "$work/dh0/class-result.txt" "$work/dh0/rom-result.txt"
        grep -q '^PASS' "$work/dh0/fsuae-result.txt"
        grep -q '^PASS' "$work/dh0/std-result.txt"
        grep -q '^PASS env shadow$' "$work/dh0/env-shadow-result.txt"
        grep -q '^CORE 4294967295$' "$work/dh0/std-out.txt"
        grep -q '^PASS' "$work/dh0/thread-result.txt"
        grep -q '^PASS' "$work/dh0/launch-result.txt"
        grep -q '^Hello from AmigaOS CLI$' "$work/dh0/cli-result.txt"
        echo "PASS CLI template output"
        grep -q '^PASS resident library and device$' "$work/dh0/resident-result.txt"
        echo "PASS resident library and device"
        grep -q '^PASS class library and dispatcher$' "$work/dh0/class-result.txt"
        grep -q '^PASS ROM resource resident$' "$work/dh0/rom-result.txt"
        grep -q '^PASS DOS handler startup, dispatch, and stop$' "$work/dh0/handler-result.txt"
        echo "PASS DOS handler startup, dispatch, and stop"
        "$amiga_link" symbolize "$binaries/crashapp.sym" \
            "$work/dh0/launch-result.txt.crash" > "$work/symbols.txt"
        if ! grep -q '^PC .*crashapp::illegal_instruction' "$work/symbols.txt"; then
            echo "FAIL crash report symbols" >&2
            cat "$work/symbols.txt" >&2
            exit 1
        fi
        echo "PASS crash report symbols"
        exit
    fi
    if ! kill -0 "$pid" 2>/dev/null; then
        echo "FAIL FS-UAE exited early" >&2
        tail -20 "$work/fsuae.log" >&2
        exit 1
    fi
    sleep 1
    elapsed=$((elapsed + 1))
done

echo "FAIL timed out after ${timeout_seconds}s" >&2
cat "$work/dh0/fsuae-result.txt" "$work/dh0/std-result.txt" "$work/dh0/thread-result.txt" >&2 2>/dev/null || true
tail -20 "$work/fsuae.log" >&2
exit 1
