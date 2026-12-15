#!/usr/bin/env bash
# Tests for scripts/pi-ble-midi.sh (T-028 step 6).
#
# Self-contained: stub rfkill (via the RFKILL override), systemctl,
# bluetoothctl and aconnect on a temporary PATH, and point BLUETOOTH_CONF at
# a temporary file. Verifies the idempotent main.conf editing, MAC validation
# and the stubbed setup/status/pair flows. Nothing touches real Bluetooth.

set -euo pipefail

HERE=$(cd "$(dirname "$0")" && pwd)
SCRIPT="$HERE/pi-ble-midi.sh"

WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT
BIN="$WORK/bin"
CONF="$WORK/main.conf"
LOG="$WORK/ble.log"
mkdir -p "$BIN"
export BLE_LOG="$LOG"
export BLUETOOTH_CONF="$CONF"
# Keep the real /usr/sbin/rfkill out of the test.
export RFKILL="$BIN/rfkill"

pass=0
fail=0
ok() { echo "ok: $*"; pass=$((pass + 1)); }
bad() { echo "FAIL: $*" >&2; fail=$((fail + 1)); }
check() { # check DESCRIPTION PATTERN FILE
	if grep -q "$2" "$3"; then ok "$1"; else bad "$1 (missing /$2/ in $(basename "$3"))"; fi
}
check_not() {
	if grep -q "$2" "$3"; then bad "$1 (unexpected /$2/ in $(basename "$3"))"; else ok "$1"; fi
}
reset_log() { : >"$LOG"; }

cat >"$BIN/rfkill" <<'EOF'
#!/usr/bin/env bash
echo "rfkill $*" >>"$BLE_LOG"
exit 0
EOF
cat >"$BIN/systemctl" <<'EOF'
#!/usr/bin/env bash
echo "systemctl $*" >>"$BLE_LOG"
case "$*" in
	"is-active bluetooth") echo "active" ;;
	*) : ;;
esac
exit 0
EOF
cat >"$BIN/bluetoothctl" <<'EOF'
#!/usr/bin/env bash
echo "bluetoothctl $*" >>"$BLE_LOG"
if [ "$1" = "--timeout" ]; then
	echo "Discovery started"
	exit 0
fi
# bluetoothctl --agent CAPABILITY COMMAND... (used by pair, headless agent).
if [ "$1" = "--agent" ]; then
	[ "$3" = "pair" ] || { echo "stub bluetoothctl: unexpected --agent call: $*" >&2; exit 1; }
	exit 0
fi
case "$1" in
	show)
		echo "Controller B8:27:EB:12:34:56"
		echo "Name: Instruments-Pi"
		echo "Powered: yes"
		;;
	devices)
		echo "Device AA:BB:CC:DD:EE:FF Some Keyboard"
		;;
	trust | pair | connect | power | pairable)
		: ;;
	*) echo "stub bluetoothctl: unexpected call: $*" >&2; exit 1 ;;
esac
exit 0
EOF
cat >"$BIN/aconnect" <<'EOF'
#!/usr/bin/env bash
echo "aconnect $*" >>"$BLE_LOG"
echo "client 128: 'Some Keyboard' [type=kernel]"
exit 0
EOF
chmod +x "$BIN"/*

run() { # run OUTFILE ARGS...
	local out="$1"
	shift
	PATH="$BIN:$PATH" "$SCRIPT" "$@" >"$out.out" 2>&1
}

echo "== setup adds a missing [Policy] section =="
cat >"$CONF" <<'EOF'
[General]
Name = Old-Name
DiscoverableTimeout = 0
EOF
run "$WORK/r" setup || bad "setup failed"
check "AutoEnable = true added" '^AutoEnable = true$' "$CONF"
check "PairableTimeout = 0 added" '^PairableTimeout = 0$' "$CONF"
check "[Policy] section appended" '^\[Policy\]$' "$CONF"
check "General survives untouched" 'DiscoverableTimeout = 0' "$CONF"
check "unrelated settings kept" '^Name = Old-Name$' "$CONF"
check "rfkill unblock bluetooth called" 'rfkill unblock bluetooth' "$LOG"
check "bluetooth.service restarted" 'systemctl restart bluetooth.service' "$LOG"
check "bluetoothctl power on called" 'bluetoothctl power on' "$LOG"
check "bluetoothctl pairable on called" 'bluetoothctl pairable on' "$LOG"
check "bluetoothctl show run" 'bluetoothctl show' "$LOG"

echo "== setup replaces a commented AutoEnable =="
cat >"$CONF" <<'EOF'
[Policy]
#AutoEnable=true
ReconnectAttempts = 7
EOF
run "$WORK/r" setup || bad "setup failed"
check "commented line uncommented to true" '^AutoEnable = true$' "$CONF"
check_not "no stale commented line left" '#AutoEnable' "$CONF"
check "unrelated [Policy] keys kept" 'ReconnectAttempts = 7' "$CONF"

echo "== setup replaces AutoEnable=false ==="
cat >"$CONF" <<'EOF'
[Policy]
AutoEnable = false
EOF
run "$WORK/r" setup || bad "setup failed"
check "false becomes true" '^AutoEnable = true$' "$CONF"
if [ "$(grep -c 'AutoEnable' "$CONF")" -eq 1 ]; then ok "exactly one AutoEnable line"; else bad "AutoEnable duplicated"; fi

echo "== setup collapses commented AND live AutoEnable into one line ==="
cat >"$CONF" <<'EOF'
[Policy]
#AutoEnable = true
ReconnectAttempts = 7
AutoEnable = false
EOF
run "$WORK/r" setup || bad "setup failed"
check "the first match becomes the setting" '^AutoEnable = true$' "$CONF"
check_not "the stale live line is dropped, not kept" 'AutoEnable = false' "$CONF"
check_not "the stale commented line is dropped" '#AutoEnable' "$CONF"
if [ "$(grep -c 'AutoEnable' "$CONF")" -eq 1 ]; then ok "exactly one AutoEnable line after dedup"; else bad "AutoEnable duplicated after dedup"; fi
check "unrelated [Policy] keys kept" 'ReconnectAttempts = 7' "$CONF"

echo "== setup --name sets Name under [General] and keeps everything else =="
cat >"$CONF" <<'EOF'
[General]
# a comment that must survive
DiscoverableTimeout = 0
Name = Old-Name

[Policy]
AutoEnable = true
EOF
run "$WORK/r" setup --name "Pi Piano" || bad "setup --name failed"
check "Name updated" '^Name = Pi Piano$' "$CONF"
check_not "old name gone" 'Old-Name' "$CONF"
check "comments preserved" '# a comment that must survive' "$CONF"
check "AutoEnable still true" '^AutoEnable = true$' "$CONF"
check "Name landed under [General], not [Policy]" '^\[General\]$' "$CONF"
# [General] must come before [Policy] still
if awk '/\[General\]/{g=1} /\[Policy\]/{if (g) exit 0; exit 1}' "$CONF"; then
	ok "section order preserved"
else
	bad "section order broken"
fi

echo "== setup --name appends a missing [General] section =="
cat >"$CONF" <<'EOF'
[Policy]
AutoEnable = true
EOF
run "$WORK/r" setup --name "Solo" || bad "setup --name (missing General) failed"
check "Name = Solo added" '^Name = Solo$' "$CONF"
check "[General] appended" '^\[General\]$' "$CONF"
if [ "$(grep -c 'AutoEnable = true' "$CONF")" -eq 1 ]; then ok "AutoEnable untouched"; else bad "AutoEnable duplicated"; fi

echo "== setup is idempotent =="
cat >"$CONF" <<'EOF'
[General]
Name = A

[Policy]
AutoEnable = false
EOF
run "$WORK/r" setup --name "A" || bad "setup 1 failed"
cp "$CONF" "$WORK/first.conf"
run "$WORK/r" setup --name "A" || bad "setup 2 failed"
if diff -u "$WORK/first.conf" "$CONF" >"$WORK/diff.txt"; then
	ok "second setup leaves the file identical"
else
	bad "second setup changed the file:" >&2
	sed 's/^/    /' "$WORK/diff.txt" >&2
fi

echo "== pair validates the MAC =="
reset_log
if run "$WORK/r" pair 12:34:56:78:9g:00; then bad "invalid hex MAC accepted"; else ok "invalid hex MAC rejected"; fi
if run "$WORK/r" pair 12:34:56:78:90; then bad "short MAC accepted"; else ok "short MAC rejected"; fi
if run "$WORK/r" pair "AA-BB-CC-DD-EE-FF"; then bad "dash-separated MAC accepted"; else ok "dash-separated MAC rejected"; fi
check_not "no bluetoothctl call on a bad MAC" 'bluetoothctl' "$LOG"

echo "== pair trusts, pairs (headless agent) and connects a valid MAC =="
reset_log
run "$WORK/r" pair AA:BB:CC:DD:EE:FF || bad "pair failed"
check "trust" 'bluetoothctl trust AA:BB:CC:DD:EE:FF' "$LOG"
check "pair registers a NoInputNoOutput agent for the headless Pi" \
	'bluetoothctl --agent NoInputNoOutput pair AA:BB:CC:DD:EE:FF' "$LOG"
check "connect" 'bluetoothctl connect AA:BB:CC:DD:EE:FF' "$LOG"
check "ALSA ports listed after pairing" 'aconnect -l' "$LOG"
check "ALSA port output shown" 'Some Keyboard' "$WORK/r.out"

echo "== status reports every subsystem =="
reset_log
run "$WORK/r" status || bad "status failed"
check "rfkill state" 'rfkill list bluetooth' "$LOG"
check "bluetooth.service state" 'systemctl is-active bluetooth' "$LOG"
check "adapter shown" 'Controller B8:27:EB:12:34:56' "$WORK/r.out"
check "paired devices listed" 'bluetoothctl devices Paired' "$LOG"
check "ALSA ports listed" 'aconnect -l' "$LOG"

echo "== scan uses the timeout =="
reset_log
run "$WORK/r" scan --seconds 3 || bad "scan failed"
check "le scan with timeout" 'bluetoothctl --timeout 3 scan le' "$LOG"
if run "$WORK/r" scan --seconds; then bad "scan without a value accepted"; else ok "scan without a value rejected"; fi

echo "== help and bad commands =="
if run "$WORK/help"; then bad "no command accepted"; else ok "no command rejected"; fi
if run "$WORK/r" frobnicate; then bad "unknown command accepted"; else ok "unknown command rejected"; fi
check "help shows setup" 'setup \[--name NAME\]' "$WORK/help.out"

echo
echo "passed $pass, failed $fail"
[ "$fail" -eq 0 ]
