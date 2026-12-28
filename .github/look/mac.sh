# Temporary: RustCord's demo on a Mac, its letters. Never merged.
OUT="$PWD/out"; mkdir -p "$OUT"; HERE=.github/look
export RUSTCORD_KEEP_OTHERS=1 RUSTCORD_DEV_INPUT=1 RUSTCORD_DEV_CONFIG="$PWD/probe-config" "RUSTCORD_DEV_VIEW=guild:rust lounge/rencord-dev" RUST_LOG=info
mkdir -p "$RUSTCORD_DEV_CONFIG"
echo '{"christmas_2026_seen":true,"whats_new_seen":"9.9.9","show_whats_new":false,"badge_offered":true,"login_warning_hidden":true,"announce_updates":false,"minimize_to_tray":false}' > "$RUSTCORD_DEV_CONFIG/prefs.json"
target/debug/rustcord --demo > "$OUT/mac.log" 2>&1 &
pid=$!; sleep 25
while read -r line; do python3 "$HERE/send.py" "send $line"; done < "$HERE/lines.txt"
sleep 4
screencapture -x "$OUT/mac.png"
grep -aiE "fonts:|panicked|error" "$OUT/mac.log" | head
kill -0 $pid && echo "still running"; kill $pid
exit 0
