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

# The test window as an application of its own, as every real one is.
W_APP="$PWD/Colours.app"
bundle() { # APP BINARY NAME ID
  mkdir -p "$1/Contents/MacOS"
  cp "$2" "$1/Contents/MacOS/$3"
  cat > "$1/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleName</key><string>$3</string>
<key>CFBundleIdentifier</key><string>$4</string>
<key>CFBundleExecutable</key><string>$3</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>1.0</string>
<key>CFBundleVersion</key><string>1</string>
<key>LSMinimumSystemVersion</key><string>11.0</string>
</dict></plist>
PLIST
  codesign -f -s - "$1"
}
bundle "$W_APP" "$T/window" colours dev.rustcord.colours
bundle "$PWD/Probe.app" "$BIN" probe dev.rustcord.probe
show() { : > "$OUT/window.txt"; open -n --stdout "$OUT/window.txt" --stderr "$OUT/window.err" "$W_APP" --args "$@"; sleep 3; cat "$OUT/window.txt"; }
hide() { pkill colours; sleep 1; }

say "What Apple's encoders make"
within 60 "$BIN" encode "$OUT/encode"

say "The list"
show 0 0
screencapture -x "$OUT/0-desktop.png"
within 60 "$BIN" list "$OUT/list"
hide

say "The whole screen, with an application's sound"
show 0 0 sound
within 60 "$BIN" display 8 "$OUT/display"
hide

say "The whole screen, with the sound of a program that isn't an application"
"$T/window" 0 0 sound & W=$!
sleep 2
within 60 "$BIN" display 5 "$OUT/display-bare"
kill $W; wait $W 2>/dev/null

say "A window that closes"
show 0 9 sound
within 60 "$BIN" window "RustCord test" 30 "$OUT/window"
hide

say "A window that is minimised and comes back"
show 0 0 sound minimise
within 60 "$BIN" window "RustCord test" 26 "$OUT/minimised"
hide

OPENS=4; [ "$(sw_vers -productVersion | cut -d. -f1)" -ge 26 ] && OPENS=12
pick() { # NAME X Y
  rm -f "$OUT/pick.log" "$OUT/pick.err"
  open -n --stdout "$OUT/pick.log" --stderr "$OUT/pick.err" "$PWD/Probe.app" --args pick 7 "$OUT/$1"
  # (macOS 26 takes longer to put its chooser up.)
  sleep "$OPENS"
  screencapture -x "$OUT/$1-1-open.png"
  "$T/click" "$2" "$3"; sleep 1
  "$T/click" "$2" "$3" click; sleep 3
  screencapture -x "$OUT/$1-2-clicked.png"
  sleep 8
  grep -v OpenH264 "$OUT/pick.log"
  pkill probe
}
say "Apple's chooser: a window"
show 0 0 sound
C=$(sed -n 's/.*centre //p' "$OUT/window.txt")
pick pick-window $C
say "Apple's chooser: the whole screen"
W=$(sed -n 's/.*screen \([0-9]*\)\..*/\1/p' "$OUT/window.txt" | head -1); W=${W:-1920}
pick pick-screen $((W - 96)) 30
say "Apple's chooser: cancelled"
pick pick-cancel $((W - 233)) 30
hide

say "Who may record the screen"
sudo sqlite3 "/Library/Application Support/com.apple.TCC/TCC.db" "select service, client, auth_value from access where client like '%rustcord%'"
exit 0
