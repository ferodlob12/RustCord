# Temporary: tries sharing on one of GitHub's Macs. Never merged.
OUT="$PWD/out"; T="$PWD/tools"; HERE=.github/mac-share
mkdir -p "$OUT" "$T"
BIN="$PWD/target/debug/examples/mac_share"
within() { perl -e 'alarm shift; exec @ARGV or die' "$@"; echo "(exit $?)"; }
say() { echo; echo "=== $*"; }

say "The Mac"
sw_vers; uname -m
system_profiler SPDisplaysDataType | grep -E "Chipset|Resolution|UI Looks|Retina|Main" | head
system_profiler SPAudioDataType | head -30
for db in "/Library/Application Support/com.apple.TCC/TCC.db" "$HOME/Library/Application Support/com.apple.TCC/TCC.db"; do
  sudo sqlite3 "$db" "select service, client, auth_value from access where service in ('kTCCServiceScreenCapture','kTCCServiceAccessibility','kTCCServicePostEvent')"
done
for tool in window click windows; do swiftc "$HERE/$tool.swift" -o "$T/$tool" 2>&1 | grep -E "error" ; done

say "The list"
"$T/window" 0 0 > "$OUT/window.txt" & W=$!
sleep 3
cat "$OUT/window.txt"
screencapture -x "$OUT/0-desktop.png"
"$T/windows"
within 60 "$BIN" list "$OUT/list"
kill $W; wait $W 2>/dev/null

say "The whole screen, with sound"
"$T/window" 0 0 sound & W=$!
sleep 2
within 60 "$BIN" display 9 "$OUT/display"
kill $W; wait $W 2>/dev/null

say "A window that becomes tall and then closes"
"$T/window" 6 12 sound & W=$!
sleep 1
within 60 "$BIN" window "RustCord test" 30 "$OUT/window"
kill $W; wait $W 2>/dev/null

say "Apple's chooser, from an application that may not record the screen"
A="$PWD/Probe.app"
mkdir -p "$A/Contents/MacOS"
cp "$BIN" "$A/Contents/MacOS/probe"
cat > "$A/Contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleName</key><string>Probe</string>
<key>CFBundleIdentifier</key><string>dev.rustcord.probe</string>
<key>CFBundleExecutable</key><string>probe</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>1.0</string>
<key>CFBundleVersion</key><string>1</string>
<key>LSMinimumSystemVersion</key><string>11.0</string>
</dict></plist>
PLIST
codesign -f -s - "$A"
"$T/window" 0 0 > "$OUT/window2.txt" & W=$!
sleep 3
cat "$OUT/window2.txt"
C=$(sed -n 's/.*centre //p' "$OUT/window2.txt")
open -n --stdout "$OUT/pick.log" --stderr "$OUT/pick.err" "$A" --args pick 9 "$OUT/pick"
sleep 4
screencapture -x "$OUT/pick-1-open.png"; "$T/windows"
"$T/click" $C; sleep 1
screencapture -x "$OUT/pick-2-over.png"; "$T/windows"
"$T/click" $C click; sleep 1
screencapture -x "$OUT/pick-3-clicked.png"; "$T/windows"
sleep 6
screencapture -x "$OUT/pick-4-sharing.png"; "$T/windows"
sleep 6
cat "$OUT/pick.log" "$OUT/pick.err"
pkill probe
kill $W
sudo sqlite3 "/Library/Application Support/com.apple.TCC/TCC.db" "select service, client, auth_value from access where client like '%probe%'"

say "The system's log about it"
log show --last 3m --style compact --predicate 'process == "probe" OR subsystem == "com.apple.ScreenCaptureKit"' 2>/dev/null | grep -viE "CFRunLoop|LaunchServices" | tail -80
exit 0
