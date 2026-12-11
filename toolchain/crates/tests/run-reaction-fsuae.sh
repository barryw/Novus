#!/bin/sh
# Test ReAction or Commodities against a disposable AmigaOS 3.2 directory boot.
set -eu
cd "$(dirname "$0")/.."
: "${AMIGA_NDK:?set AMIGA_NDK}"
: "${AMIGA_OS_ROOT:?set AMIGA_OS_ROOT}"

fsuae=${FSUAE:-/Applications/FS-UAE.app/Contents/MacOS/fs-uae}
kickstart=${KICKSTART:-$HOME/Documents/FS-UAE/Kickstarts/kicka1200.rom}
timeout_seconds=${FSUAE_TIMEOUT:-60}
volume_label=${AMIGA_OS_LABEL:-A1200-DH0}
mode=${REACTION_MODE:-smoke}
case "$mode" in smoke|gui|commodity|datatype|qoi|worker) ;; *) echo "invalid REACTION_MODE: $mode" >&2; exit 2 ;; esac
if [ "$mode" = commodity ]; then
    sh build.sh commodityprobe >/dev/null
    program=commodityprobe
elif [ "$mode" = datatype ]; then
    sh build.sh datatypeprobe >/dev/null
    program=datatypeprobe
elif [ "$mode" = qoi ]; then
    sh build.sh --datatype qoi >/dev/null
    sh build.sh qoiprobe >/dev/null
    program=qoiprobe
elif [ "$mode" = worker ]; then
    sh build.sh workerprobe >/dev/null
    program=workerprobe
else
    sh build.sh reactioncheck >/dev/null
    program=reactioncheck
fi
commodity_artifact=${COMMODITY_ARTIFACT:-}
commodity_name=
workbench_artifact=${WORKBENCH_ARTIFACT:-}
workbench_name=
datatype_artifact=${DATATYPE_ARTIFACT:-}
datatype_name=
work=$(mktemp -d /private/tmp/miggy-reaction-XXXXXX)
pid=
cleanup() {
    if [ -n "$pid" ]; then
        kill "$pid" 2>/dev/null || true
        wait "$pid" 2>/dev/null || true
    fi
    case "$work" in /private/tmp/miggy-reaction-*) rm -rf "$work" ;; esac
}
trap cleanup EXIT INT TERM

cp -R "$AMIGA_OS_ROOT" "$work/dh0"
mkdir -p "$work/base"
cp "target/m68020-unknown-amigaos/release/$program" "$work/dh0/C/$program"
if [ "$mode" = commodity ] && [ -n "$commodity_artifact" ]; then
    commodity_name=${commodity_artifact##*/}
    cp "$commodity_artifact" "$work/dh0/C/$commodity_name"
fi
if [ "$mode" = commodity ] && [ -n "$workbench_artifact" ]; then
    workbench_name=${workbench_artifact##*/}
    cp "$workbench_artifact" "$workbench_artifact.info" "$work/dh0/C/"
    cp target/m68020-unknown-amigaos/release/fsprobe \
        target/m68020-unknown-amigaos/release/launchprobe "$work/dh0/C/"
fi
if [ "$mode" = datatype ] || [ "$mode" = qoi ]; then
    if [ "$mode" = qoi ]; then
        datatype_artifact=target/m68020-unknown-amigaos/release/qoi.datatype
    else
        : "${datatype_artifact:?set DATATYPE_ARTIFACT}"
    fi
    datatype_file=${datatype_artifact##*/}
    datatype_name=${datatype_file%.datatype}
    cp "$datatype_artifact" "$work/dh0/Classes/DataTypes/"
    cp "${datatype_artifact%.datatype}.dtyp" "$work/dh0/Devs/DataTypes/$datatype_name"
    if [ "$mode" = qoi ]; then
        python3 tests/make-qoi-fixture.py "$work/dh0"
    else
        # datatype-stub format: RUSTDT, 16-bit width and height, RGB rows.
        printf 'RUSTDT\000\002\000\002\377\000\000\000\377\000\000\000\377\377\377\377' > "$work/dh0/sample.rdt"
        printf 'RUSTDT\000\002\000\002\377\000\000' > "$work/dh0/broken.rdt"
    fi
fi
# hostdir-kick answers FS-UAE's lost directory-drive replies (OS_DEFECTS.md); NOVUS_NO_KICK=1 leaves it out.
kick=$(python3 ../smoke/fsuae_kick.py "$work/dh0")
awk -v kick="$kick" -v mode="$mode" -v commodity="$commodity_name" -v workbench="$workbench_name" -v datatype="$datatype_name" '
    BEGIN { if (kick != "") print kick; print "Echo boot >SYS:stage-boot.txt" }
    { print }
    /^LoadWB$/ {
        print "Wait 5"
        print "Echo ready >SYS:stage-ready.txt"
        print "FailAt 21"
        if (mode == "gui") print "C:reactioncheck gui >SYS:reaction-result.txt"
        else if (mode == "commodity") {
            if (commodity != "") print "C:commodityprobe C:" commodity " " commodity " >SYS:reaction-result.txt"
            else print "C:commodityprobe >SYS:reaction-result.txt"
            if (workbench != "") {
                print "C:launchprobe SYS:C/" workbench " open >SYS:workbench-open.txt"
                print "C:fsprobe"
            }
        }
        else if (mode == "datatype") {
            print "C:AddDataTypes REFRESH >SYS:adddatatypes.txt"
            print "C:datatypeprobe SYS:sample.rdt " datatype " SYS:broken.rdt >SYS:reaction-result.txt"
        }
        else if (mode == "qoi") {
            print "C:AddDataTypes REFRESH >SYS:adddatatypes.txt"
            print "C:qoiprobe SYS:sample.qoi SYS:broken.qoi >SYS:reaction-result.txt"
        }
        else if (mode == "worker") print "C:workerprobe >SYS:reaction-result.txt"
        else print "C:reactioncheck >SYS:reaction-result.txt"
        print "Echo done >SYS:reaction-done.txt"
    }
' "$AMIGA_OS_ROOT/S/Startup-Sequence" > "$work/dh0/S/Startup-Sequence"
cat > "$work/test.fs-uae" <<EOF
[fs-uae]
base_dir = $work/base
amiga_model = A1200/020
kickstart_file = $kickstart
chip_memory = 2048
fast_memory = 8192
hard_drive_0 = $work/dh0
hard_drive_0_label = $volume_label
fullscreen = 0
initial_input_grab = 0
automatic_input_grab = 0
volume = 0
EOF

"$fsuae" "$work/test.fs-uae" > "$work/fsuae.log" 2>&1 &
pid=$!
elapsed=0
announced=0
while [ "$elapsed" -lt "$timeout_seconds" ]; do
    if [ "$mode" = gui ] && [ "$announced" -eq 0 ] && \
        grep -q '^reactiongui ready$' "$work/dh0/reaction-result.txt" 2>/dev/null; then
        echo 'reactiongui ready'
        announced=1
    fi
    if [ -f "$work/dh0/reaction-done.txt" ]; then
        cat "$work/dh0/reaction-result.txt"
        if [ "$mode" = gui ]; then grep -q '^reactiongui ok$' "$work/dh0/reaction-result.txt"
        elif [ "$mode" = commodity ]; then
            grep -q '^PASS .*commodity registration and .*cleanup$' "$work/dh0/reaction-result.txt"
            [ -n "$commodity_name" ] || grep -q '^PASS commodity queued commands$' "$work/dh0/reaction-result.txt"
        elif [ "$mode" = datatype ]; then
            cat "$work/dh0/adddatatypes.txt"
            grep -q '^PASS datatype descriptor and object$' "$work/dh0/reaction-result.txt"
        elif [ "$mode" = qoi ]; then
            cat "$work/dh0/adddatatypes.txt"
            grep -q '^PASS QOI datatype pixels$' "$work/dh0/reaction-result.txt"
        elif [ "$mode" = worker ]; then
            grep -q '^PASS DOS device registration$' "$work/dh0/reaction-result.txt"
            grep -q '^PASS DOS handler volume identity$' "$work/dh0/reaction-result.txt"
            grep -q '^PASS worker job and shutdown$' "$work/dh0/reaction-result.txt"
            grep -q '^PASS named semaphore across processes$' "$work/dh0/reaction-result.txt"
        else grep -q '^reactioncheck ok$' "$work/dh0/reaction-result.txt"; fi
        if [ -n "$workbench_name" ]; then
            cat "$work/dh0/fsuae-result.txt"
            grep -q '^PASS window, pixels, close gadget$' "$work/dh0/fsuae-result.txt"
        fi
        exit
    fi
    if ! kill -0 "$pid" 2>/dev/null; then break; fi
    sleep 1
    elapsed=$((elapsed + 1))
done
echo "reactioncheck timed out after ${elapsed}s" >&2
for file in "$work"/dh0/stage-*.txt; do
    if [ -f "$file" ]; then basename "$file" >&2; fi
done
if [ -f "$work/dh0/reaction-result.txt" ]; then cat "$work/dh0/reaction-result.txt" >&2; fi
tail -12 "$work/fsuae.log" >&2
exit 1
