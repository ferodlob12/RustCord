# Temporary: RustCord's demo on a virtual screen, its letters and mouse pointers. Never merged.
OUT="$PWD/out"; mkdir -p "$OUT"; HERE=.github/look
say() { echo; echo "=== $*"; }
export RUSTCORD_KEEP_OTHERS=1 RUSTCORD_DEV_INPUT=1 RUSTCORD_DEV_CONFIG="$PWD/probe-config" "RUSTCORD_DEV_VIEW=guild:rust lounge/rencord-dev" RUST_LOG=info
mkdir -p "$RUSTCORD_DEV_CONFIG"
echo '{"christmas_2026_seen":true,"whats_new_seen":"9.9.9","show_whats_new":false,"badge_offered":true,"login_warning_hidden":true,"announce_updates":false,"minimize_to_tray":false}' > "$RUSTCORD_DEV_CONFIG/prefs.json"
export GSETTINGS_BACKEND=keyfile
say "fontconfig's list"
fc-match --sort --format '%{file}\t%{index}\n' sans-serif | wc -l
time fc-match --sort --format '%{file}\t%{index}\t%{charset}\n' sans-serif > "$OUT/fc.txt"; ls -la "$OUT/fc.txt"; cut -c1-150 "$OUT/fc.txt" | head -5
Xvfb :77 -screen 0 1400x900x24 > /dev/null 2>&1 & sleep 2
export DISPLAY=:77
xsetroot -cursor_name left_ptr 2>/dev/null
round() { # NAME
  say "$1"
  rm -f "$TMPDIR/rustcord-dev-input.txt" /tmp/rustcord-dev-input.txt
  target/debug/rustcord --demo > "$OUT/$1.log" 2>&1 &
  pid=$!; sleep 14
  if [ "$1" = plain ]; then
    while read -r line; do python3 "$HERE/send.py" "send $line"; done < "$HERE/lines.txt"
    sleep 2
  fi
  for at in "141 263 hand" "640 763 text" "700 330 arrow"; do
    set -- "$1" $at
    xdotool mousemove 5 5; sleep 0.4; xdotool mousemove "$2" "$3"; sleep 0.8; xdotool mousemove_relative 1 1; sleep 0.8
    maim "$OUT/$1-$4.png"
  done
  grep -aiE "fonts:|pointer|panicked|error" "$OUT/$1.log" | head -20
  if kill -0 $pid 2>/dev/null; then echo "still running"; else echo "ENDED"; tail -20 "$OUT/$1.log"; fi
  kill $pid; sleep 2
}
round plain
mkdir -p ~/.config/gtk-3.0; printf '[Settings]\ngtk-cursor-theme-name=DMZ-Black\ngtk-cursor-theme-size=48\n' > ~/.config/gtk-3.0/settings.ini
round ini
rm ~/.config/gtk-3.0/settings.ini
gsettings set org.gnome.desktop.interface cursor-theme DMZ-Black; gsettings set org.gnome.desktop.interface cursor-size 32; gsettings get org.gnome.desktop.interface cursor-theme
round gsettings
export XCURSOR_THEME=redglass
round env
exit 0
