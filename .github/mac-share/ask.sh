# Temporary: when macOS 26 tells RustCord what was picked in Apple's chooser. Never merged.
OUT="$PWD/out"; T="$PWD/tools"; HERE=.github/mac-share
mkdir -p "$OUT" "$T"
say() { echo; echo "=== $*"; }
sw_vers; uname -m
for tool in window click; do swiftc "$HERE/$tool.swift" -o "$T/$tool" 2>&1 | grep -E "error"; done
export RUSTCORD_KEEP_OTHERS=1 RUSTCORD_DEV_INPUT=1 RUSTCORD_DEV_CALL=connected RUSTCORD_PROBE_GOLIVE=1
export RUSTCORD_DEV_CONFIG="$PWD/probe-config" "RUSTCORD_DEV_VIEW=guild:rust lounge/hangout"
mkdir -p "$RUSTCORD_DEV_CONFIG"
echo '{"christmas_2026_seen":true,"whats_new_seen":"9.9.9","show_whats_new":false,"badge_offered":true,"login_warning_hidden":true,"announce_updates":false,"minimize_to_tray":false}' > "$RUSTCORD_DEV_CONFIG/prefs.json"
APP="$PWD/RustCord.app"; mkdir -p "$APP/Contents/MacOS"
cp "$PWD/target/debug/rustcord" "$APP/Contents/MacOS/rustcord"
sed 's/@VERSION@/0.4.62/' packaging/macos/Info.plist > "$APP/Contents/Info.plist"
codesign -f -s - "$APP"
for v in RUSTCORD_KEEP_OTHERS RUSTCORD_DEV_INPUT RUSTCORD_DEV_CALL RUSTCORD_PROBE_GOLIVE RUSTCORD_DEV_CONFIG RUSTCORD_DEV_VIEW; do launchctl setenv "$v" "$(printenv $v)"; done
launchctl setenv RUST_LOG "info,rustcord=debug"
WIDE=1920
round() { # NAME VARIANT X Y
  say "$1 (variant: $2)"
  launchctl setenv RUSTCORD_PICK_VARIANT "$2"
  rm -f "$RUSTCORD_DEV_CONFIG/rustcord-test.log"
  open -n --stdout "$OUT/$1.log" --stderr "$OUT/$1.err" "$APP" --args --demo
  sleep 14
  python3 "$HERE/drive.py" "$1" "$OUT" "$T" tile:0 wait:12 screen:1-chooser "click:$3 $4" wait:2 screen:2-after-3s wait:7 screen:3-after-10s wait:20 screen:4-after-30s wait:30 screen:5-after-60s shot:window
  date -u +%H:%M:%S.000
  grep -hiE "chooser|panicked|go live|error" "$OUT/$1.log" "$OUT/$1.err" | head -30
  pkill -f RustCord.app; sleep 3
}
round screen "" $((WIDE - 96)) 30
round window "" 960 480
round cancel "" $((WIDE - 233)) 30
round screen-plain plain $((WIDE - 96)) 30
round screen-changes changes $((WIDE - 96)) 30
exit 0
