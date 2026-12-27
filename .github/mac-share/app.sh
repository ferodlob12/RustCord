# Temporary: RustCord itself in demo mode, with its Go Live window. Never merged.
OUT="$PWD/out"; T="$PWD/tools"; HERE=.github/mac-share
BIN="$PWD/target/debug/rustcord"
W_APP="$PWD/Colours.app"
say() { echo; echo "=== $*"; }
show() { : > "$OUT/window.txt"; open -n --stdout "$OUT/window.txt" --stderr "$OUT/window.err" "$W_APP" --args "$@"; sleep 3; cat "$OUT/window.txt"; }
hide() { pkill colours; sleep 1; }
WIDE=$(sed -n 's/.*screen \([0-9]*\)\..*/\1/p' "$OUT/window.txt" | head -1); WIDE=${WIDE:-1920}
export RUSTCORD_KEEP_OTHERS=1 RUSTCORD_DEV_INPUT=1 RUSTCORD_DEV_CALL=connected RUSTCORD_PROBE_GOLIVE=1
export RUSTCORD_DEV_CONFIG="$PWD/probe-config" "RUSTCORD_DEV_VIEW=guild:rust lounge/hangout"
mkdir -p "$RUSTCORD_DEV_CONFIG"
echo '{"christmas_2026_seen":true,"whats_new_seen":"9.9.9","show_whats_new":false,"badge_offered":true,"login_warning_hidden":true,"announce_updates":false,"minimize_to_tray":false}' > "$RUSTCORD_DEV_CONFIG/prefs.json"

say "RustCord with the permission: it lists screens and windows itself"
show 0 0
C=$(sed -n 's/.*centre //p' "$OUT/window.txt")
RUST_LOG="info,rustcord=debug" "$BIN" --demo > "$OUT/app-list.log" 2>&1 & P=$!
sleep 14
python3 "$HERE/drive.py" app-list "$OUT" "$T" shot:windows tab:1/3 wait:1 shot:screens tab:2/3 wait:2 shot:devices screen:desktop tab:1/3 tile:0 wait:2 shot:picked
ps -o rss=,time= -p $P
kill $P; wait $P 2>/dev/null; grep -iE "panicked|go live|error" "$OUT/app-list.log" | head -20

say "RustCord as an application without the permission: Apple's chooser"
APP="$PWD/RustCord.app"; mkdir -p "$APP/Contents/MacOS"
cp "$BIN" "$APP/Contents/MacOS/rustcord"
sed 's/@VERSION@/0.4.62/' packaging/macos/Info.plist > "$APP/Contents/Info.plist"
codesign -f -s - "$APP"
for v in RUSTCORD_KEEP_OTHERS RUSTCORD_DEV_INPUT RUSTCORD_DEV_CALL RUSTCORD_PROBE_GOLIVE RUSTCORD_DEV_CONFIG RUSTCORD_DEV_VIEW; do launchctl setenv "$v" "$(printenv $v)"; done
launchctl setenv RUST_LOG "info,rustcord=debug"
open -n --stdout "$OUT/app-ask.log" --stderr "$OUT/app-ask.err" "$APP" --args --demo
sleep 14
python3 "$HERE/drive.py" app-ask "$OUT" "$T" shot:window tile:0 wait:4 screen:chooser "click:$C" wait:3 screen:after shot:after
pkill -f RustCord.app; sleep 1
grep -hiE "panicked|go live|error" "$OUT/app-ask.log" "$OUT/app-ask.err" | head -20
hide
exit 0
