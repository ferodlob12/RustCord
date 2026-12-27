# Temporary: tries Apple's video reader and notifications on GitHub's Macs. Never merged.
OUT="$PWD/out"; T="$PWD/tools"; HERE=.github/mac-video
mkdir -p "$OUT" "$T"
within() { perl -e 'alarm shift; exec @ARGV or die' "$@"; echo "(exit $?)"; }
say() { echo; echo "=== $*"; }
sw_vers; uname -m
swiftc "$HERE/read.swift" -o "$T/read" 2>&1 | grep error
swiftc "$HERE/notify.swift" -o "$T/notify" 2>&1 | grep error
swiftc .github/mac-share/click.swift -o "$T/click" 2>&1 | grep error
say "Reading videos"
within 180 "$T/read" "$PWD/$HERE" "https://raw.githubusercontent.com/$GITHUB_REPOSITORY/$GITHUB_SHA/$HERE"
say "Notifications"
APP="$PWD/Notes.app"; mkdir -p "$APP/Contents/MacOS"
cp "$T/notify" "$APP/Contents/MacOS/notes"
cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleName</key><string>Notes Test</string>
<key>CFBundleIdentifier</key><string>dev.rustcord.notes</string>
<key>CFBundleExecutable</key><string>notes</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>1.0</string>
<key>CFBundleVersion</key><string>1</string>
<key>LSMinimumSystemVersion</key><string>11.0</string>
</dict></plist>
PLIST
codesign -f -s - "$APP"
sips -s format png /System/Library/CoreServices/DefaultDesktop.heic --out "$OUT/avatar.png" -Z 128 >/dev/null 2>&1 || true
open -n --stdout "$OUT/notes.log" --stderr "$OUT/notes.err" "$APP" --args "$OUT/avatar.png"
sleep 5; screencapture -x "$OUT/note-1-asked.png"
WIDE=$(system_profiler SPDisplaysDataType | sed -n 's/.*Resolution: \([0-9]*\) x.*/\1/p' | head -1); WIDE=${WIDE:-1920}
# The question sits in the top right corner: point at it, so that its Options button shows, and allow.
"$T/click" $((WIDE - 100)) 60; sleep 2; screencapture -x "$OUT/note-2-pointed.png"
"$T/click" $((WIDE - 60)) 80 click; sleep 2; screencapture -x "$OUT/note-3-clicked.png"
"$T/click" $((WIDE - 60)) 110 click; sleep 3; screencapture -x "$OUT/note-4-allowed.png"
sleep 14; cat "$OUT/notes.log" "$OUT/notes.err"
exit 0
