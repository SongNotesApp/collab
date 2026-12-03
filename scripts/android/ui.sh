# Source me: small adb helpers for driving the phone app headless (needs COLLAB_SEMANTICS=true so
# uiautomator can see Flutter widgets). ADB and SERIAL come from the environment.
: "${ADB:=adb}"
: "${SERIAL:=emulator-5600}"
ad() { "$ADB" -s "$SERIAL" "$@"; }

# Prints one line per labelled node: label|x|y (label is text or content-desc, newlines as " / ").
ui_nodes() {
  # a dump fails ("could not get idle state") while the app keeps redrawing; never read an old one
  ad shell rm -f /sdcard/ui.xml
  ad shell uiautomator dump /sdcard/ui.xml 2>&1 | grep -v "dumped to" >&2
  ad shell cat /sdcard/ui.xml 2>/dev/null | perl -ne '
    while (/<node ([^>]*)>/g) {
      my $a = $1;
      my ($t) = $a =~ / text="([^"]*)"/; my ($d) = $a =~ /content-desc="([^"]*)"/;
      my ($x1, $y1, $x2, $y2) = $a =~ /bounds="\[(\d+),(\d+)\]\[(\d+),(\d+)\]"/;
      my $l = join(" ", grep { length } $t, $d); next unless length $l;
      $l =~ s/&#10;/ \/ /g; $l =~ s/&amp;/&/g; $l =~ s/&quot;/"/g; $l =~ s/&lt;/</g; $l =~ s/&gt;/>/g;
      printf "%s|%d|%d\n", $l, ($x1 + $x2) / 2, ($y1 + $y2) / 2;
    }'
}

# ui_wait REGEX [SECONDS]: waits until a node label matches; prints the first match.
ui_wait() {
  local re=$1 secs=${2:-30} i=0 hit
  while [ "$i" -lt "$secs" ]; do
    hit=$(ui_nodes | ui_match "$re") && [ -n "$hit" ] && { echo "$hit"; return 0; }
    sleep 1; i=$((i + 1))
  done
  echo "ui_wait: no node matching /$re/ after ${secs}s" >&2; return 1
}

# ui_tap REGEX [SECONDS]: taps the centre of the first node whose label matches.
ui_tap() {
  local hit; hit=$(ui_wait "$@") || return 1
  local y=${hit##*|} rest=${hit%|*}; local x=${rest##*|}
  ad shell input tap "$x" "$y"; sleep 1
}

# ui_type TEXT: types into the focused field.
ui_type() { ad shell input text "$(printf %s "$1" | sed 's/ /%s/g')"; sleep 1; }

# ui_shot NAME: saves a screenshot to $SHOTS/NAME.png.
ui_shot() { ad exec-out screencap -p > "${SHOTS:-.}/$1.png"; }

# ui_field N: taps the Nth (1-based) text field on screen.
ui_field() {
  ad shell rm -f /sdcard/ui.xml
  ad shell uiautomator dump /sdcard/ui.xml >/dev/null 2>&1
  local xy; xy=$(ad shell cat /sdcard/ui.xml | perl -ne '
    while (/<node ([^>]*)>/g) { my $a = $1; next unless $a =~ /class="android.widget.EditText"/;
      my ($x1, $y1, $x2, $y2) = $a =~ /bounds="\[(\d+),(\d+)\]\[(\d+),(\d+)\]"/;
      printf "%d %d\n", ($x1 + $x2) / 2, ($y1 + $y2) / 2 }' | sed -n "${1}p")
  [ -n "$xy" ] || { echo "ui_field: no text field $1" >&2; return 1; }
  ad shell input tap $xy; sleep 1
}

# ui_match REGEX: filters ui_nodes output to the first line whose label matches.
ui_match() {
  RE=$1 perl -ne '($l) = /^(.*)\|\d+\|\d+$/; if ($l =~ /$ENV{RE}/) { print; exit }'
}

# ui_hide_keyboard: closes the soft keyboard if it is up (it covers the tab bar).
ui_hide_keyboard() {
  if ad shell dumpsys input_method | grep -q "mInputShown=true"; then ad shell input keyevent KEYCODE_BACK; sleep 1; fi
}
