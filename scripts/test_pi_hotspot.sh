#!/usr/bin/env bash
# Tests for scripts/pi-hotspot.sh (T-028 step 5).
#
# Self-contained: runs the script against stub nmcli/iw/ip binaries on a
# temporary PATH, so nothing touches NetworkManager. Verifies PSK validation
# (bytewise, spaces and glob characters intact), idempotent install and its
# options, the client-priority warning, up/down/status/uninstall and the
# test-fallback restore guarantee (by UUID), including on SIGTERM and with a
# failing restore.

set -euo pipefail

HERE=$(cd "$(dirname "$0")" && pwd)
SCRIPT="$HERE/pi-hotspot.sh"

WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT
BIN="$WORK/bin"
STATE="$WORK/state"
LOG="$WORK/nmcli.log"
ARGS="$WORK/nmcli.args"
UUID_HOME="11111111-2222-3333-4444-555555555555"
UUID_COLON="22222222-3333-4444-5555-666666666666"
export NMCLI_LOG="$LOG"
export NMCLI_ARGS="$ARGS"
mkdir -p "$BIN" "$STATE"

pass=0
fail=0
ok() { echo "ok: $*"; pass=$((pass + 1)); }
bad() { echo "FAIL: $*" >&2; fail=$((fail + 1)); }
check() { # check DESCRIPTION EXPECTED_PATTERN FILE
	if grep -q "$2" "$3"; then ok "$1"; else bad "$1 (missing /$2/ in $(basename "$3"))"; fi
}
check_not() {
	if grep -q "$2" "$3"; then bad "$1 (unexpected /$2/)"; else ok "$1"; fi
}
check_exact() { # check_exact DESCRIPTION EXPECTED_LINE FILE
	if grep -Fxq -- "$2" "$3"; then ok "$1"; else bad "$1 (missing exact line '$2' in $(basename "$3"))"; fi
}

cat >"$BIN/nmcli" <<EOF
#!/usr/bin/env bash
set -u
echo "nmcli \$*" >>"\$NMCLI_LOG"
for arg in "\$@"; do printf 'ARG:%s\n' "\$arg" >>"\$NMCLI_ARGS"; done
case "\$*" in
	"connection show "*)
		# Existence check for a named profile (no flags).
		[ -f "\$STATE_DIR/profile" ] && exit 0 || exit 1 ;;
	"connection add "*)
		: >"\$STATE_DIR/profile"
		echo "Connection successfully added." ;;
	"connection modify "*)
		[ -f "\$STATE_DIR/profile" ] || { echo "no profile" >&2; exit 1; }
		echo "successfully modified" ;;
	"connection delete "*)
		rm -f "\$STATE_DIR/profile"
		echo "successfully deleted" ;;
	"connection up instruments-hotspot" | "connection up my-hot")
		echo "hotspot-up" >>"\$STATE_DIR/events"
		echo "Connection successfully activated" ;;
	"connection down "*)
		echo "hotspot-down" >>"\$STATE_DIR/events"
		echo "Connection successfully deactivated" ;;
	"connection up HomeWifi")
		echo "client-up-HomeWifi" >>"\$STATE_DIR/events"
		echo "Connection successfully activated" ;;
	"connection up uuid $UUID_HOME" | "connection up uuid $UUID_COLON")
		echo "client-up-uuid" >>"\$STATE_DIR/events"
		echo "Connection successfully activated"
		if [ -f "\$STATE_DIR/restore-fails" ]; then
			echo "Error: could not reactivate connection" >&2
			exit 1
		fi ;;
	"device connect wlan0")
		echo "dev-connect" >>"\$STATE_DIR/events"
		echo "Device successfully reconnected" ;;
	"-t -f AUTOCONNECT-PRIORITY,TYPE,NAME connection show")
		cat "\$STATE_DIR/profiles" 2>/dev/null ;;
	"-t -f UUID,DEVICE,NAME connection show --active")
		cat "\$STATE_DIR/active" 2>/dev/null ;;
	"-t -f DEVICE,NAME connection show --active")
		cut -d: -f2- "\$STATE_DIR/active" 2>/dev/null ;;
	"-g GENERAL.STATE device show wlan0")
		echo "connected" ;;
	"device show wlan0")
		echo "GENERAL.DEVICE: wlan0"
		echo "GENERAL.STATE: 100 (connected)" ;;
	"-g connection.autoconnect-priority connection show instruments-hotspot")
		echo "-100" ;;
	"-g 802-11-wireless.ssid connection show instruments-hotspot")
		echo "Instruments-Pi" ;;
	"-g ipv4.addresses connection show instruments-hotspot")
		echo "10.42.0.1/24" ;;
	*)
		echo "stub nmcli: unexpected call: nmcli \$*" >&2
		exit 1 ;;
esac
EOF
cat >"$BIN/iw" <<'EOF'
#!/usr/bin/env bash
echo "iw $*" >>"${IW_LOG:-/dev/null}"
echo "Interface wlan0"
echo "ssid Instruments-Pi"
echo "type AP"
EOF
cat >"$BIN/ip" <<'EOF'
#!/usr/bin/env bash
echo "ip $*" >>"${IP_LOG:-/dev/null}"
echo "2: wlan0: <BROADCAST,MULTICAST,UP,LOWER_UP> mtu 1500"
echo "inet 10.42.0.1/24 brd 10.42.0.255 scope global wlan0"
EOF
chmod +x "$BIN/nmcli" "$BIN/iw" "$BIN/ip"
export STATE_DIR="$STATE"
: >"$LOG"
: >"$ARGS"
: >"$STATE/events"
printf '3:802-11-wireless:HomeWifi\n' >"$STATE/profiles"
printf '%s:wlan0:HomeWifi\n' "$UUID_HOME" >"$STATE/active"

run() { # run OUTFILE ARGS... ; captures stderr+stdout in OUTFILE.out
	local out="$1"
	shift
	PATH="$BIN:$PATH" "$SCRIPT" "$@" >"$out.out" 2>&1
}

echo "== PSK validation =="
if run "$WORK/r" install; then bad "missing PSK accepted"; else ok "missing PSK rejected"; fi
if run "$WORK/r" install --psk 7chars7; then bad "short PSK accepted"; else ok "short PSK rejected"; fi
if run "$WORK/r" install --psk "$(printf 'x%.0s' {1..64})"; then bad "64-char PSK accepted"; else ok "64-char PSK rejected"; fi
if run "$WORK/r" install --psk 'has tab	in it'; then bad "control-char PSK accepted"; else ok "control-char PSK rejected"; fi
if run "$WORK/r" install --psk 'passé-wpa-123'; then bad "non-ASCII PSK accepted"; else ok "non-ASCII PSK rejected"; fi
if run "$WORK/r" install --psk "$(printf 'pass1234\n5678')"; then bad "embedded-newline PSK accepted"; else ok "embedded-newline PSK rejected"; fi
if run "$WORK/r" install --psk $'pass1234\n'; then bad "trailing-newline PSK accepted"; else ok "trailing-newline PSK rejected"; fi
if run "$WORK/r" install --psk '8charss8'; then ok "8-char PSK accepted at the boundary"; else bad "8-char PSK rejected"; fi
rm -f "$STATE/profile"

echo "== PSK travels to nmcli as one intact argument =="
run "$WORK/r" install --psk 'piano room' || bad "install with spaces in PSK failed"
check_exact "PSK with spaces reaches nmcli as one argument" 'ARG:piano room' "$ARGS"
run "$WORK/r" install --psk 'pass*word?' || bad "install with glob chars in PSK failed"
check_exact "PSK with glob characters reaches nmcli unexpanded" 'ARG:pass*word?' "$ARGS"
check "PSK lands in the add command" 'wifi-sec.psk piano room' "$LOG"
: >"$LOG"
: >"$ARGS"
rm -f "$STATE/profile"

echo "== fresh install vs idempotent update =="
run "$WORK/r" install --psk 'hunter2hunter2' || bad "fresh install failed"
check "fresh install adds the profile" \
	'connection add type wifi ifname wlan0 con-name instruments-hotspot ssid Instruments-Pi' \
	"$LOG"
check "install sets ap mode + shared IP" 'ipv4.method shared' "$LOG"
check "install sets wpa-psk/ccmp" 'wifi-sec.pairwise ccmp' "$LOG"
check "install sets the fallback priority" 'connection.autoconnect-priority -100' "$LOG"
: >"$LOG"
run "$WORK/r" install --psk 'hunter2hunter2' || bad "second install failed"
check "second install modifies, not adds" 'connection modify instruments-hotspot' "$LOG"
check_not "second install does not add again" 'connection add ' "$LOG"

echo "== install options =="
rm -f "$STATE/profile"
: >"$LOG"
run "$WORK/r" install --psk 'hunter2hunter2' --ssid 'Pi:Live' --iface wlan1 \
	--ip 192.168.5.1/24 --priority -50 --name my-hot ||
	bad "install with options failed"
check "custom profile name used" 'con-name my-hot' "$LOG"
check "custom ssid used" 'ssid Pi:Live' "$LOG"
check "custom iface used" 'ifname wlan1' "$LOG"
check "custom ip used" 'ipv4.addresses 192.168.5.1/24' "$LOG"
check "custom priority used" 'connection.autoconnect-priority -50' "$LOG"
rm -f "$STATE/profile"

echo "== client priority warning =="
printf '3:802-11-wireless:HomeWifi\n-100:802-11-wireless:SlowLan\n-200:802-11-wireless:Worse\n' >"$STATE/profiles"
run "$WORK/r" install --psk 'hunter2hunter2' || bad "install failed"
check "warns about SlowLan at the hotspot priority" 'SlowLan has autoconnect-priority -100 <= hotspot -100' "$WORK/r.out"
check "warns about Worse below it" 'Worse has autoconnect-priority -200 <= hotspot -100' "$WORK/r.out"
check_not "no warning for a healthy client" 'HomeWifi has autoconnect-priority' "$WORK/r.out"
# A colon in the profile name must not shift the fields.
printf -- '-100:802-11-wireless:Home:Wifi\n' >"$STATE/profiles"
run "$WORK/r" install --psk 'hunter2hunter2' || bad "install failed"
check "warns about a colon-named client by its full name" 'Home:Wifi has autoconnect-priority -100 <= hotspot -100' "$WORK/r.out"
printf '3:802-11-wireless:HomeWifi\n' >"$STATE/profiles"

echo "== up, down, status, uninstall =="
run "$WORK/r" up || bad "up failed"
check "up activates the profile" 'connection up instruments-hotspot' "$LOG"
run "$WORK/r" down || bad "down failed"
check "down deactivates and reconnects the device" 'device connect wlan0' "$LOG"
: >"$LOG"
run "$WORK/r" down --wifi HomeWifi || bad "down --wifi failed"
check "down --wifi reconnects the named client" 'connection up HomeWifi' "$LOG"
run "$WORK/r" status || bad "status failed"
check "status shows the active client" '^HomeWifi$' "$WORK/r.out"
check "status shows the hotspot ssid" 'ssid: Instruments-Pi' "$WORK/r.out"
check "status shows the hotspot ip" 'ip: 10.42.0.1/24' "$WORK/r.out"
check "status shows the priority" 'priority: -100' "$WORK/r.out"
check "status calls iw" 'iw dev wlan0 info' "$WORK/r.out"

echo "== status anchors the interface =="
printf -- '99999999-8888-7777-6666-555555555555:p2p-dev-wlan0:P2P Link\n' >"$STATE/active"
run "$WORK/r" status || bad "status failed"
check_exact "p2p-dev-wlan0 is not wlan0: no client shown" 'none' "$WORK/r.out"
printf -- '%s:wlan0:HomeWifi\n99999999-8888-7777-6666-555555555555:p2p-dev-wlan0:P2P Link\n' "$UUID_HOME" >"$STATE/active"
run "$WORK/r" status || bad "status failed"
check_exact "status still shows the real client" 'HomeWifi' "$WORK/r.out"
check_not "status does not show the p2p link" 'P2P Link' "$WORK/r.out"
printf -- '%s:wlan0:HomeWifi\n' "$UUID_HOME" >"$STATE/active"

run "$WORK/r" uninstall || bad "uninstall failed"
if [ -e "$STATE/profile" ]; then bad "uninstall left the profile"; else ok "uninstall deleted the profile"; fi
run "$WORK/r" uninstall && check "second uninstall is a no-op" 'no hotspot profile' "$WORK/r.out" || bad "second uninstall failed"

echo "== test-fallback restores the previous client by UUID =="
: >"$LOG"
: >"$STATE/events"
PATH="$BIN:$PATH" "$SCRIPT" test-fallback --seconds 1 --log "$WORK/fallback.log" >"$WORK/r.out" 2>&1 ||
	bad "test-fallback failed"
check "test-fallback brings the hotspot up" 'connection up instruments-hotspot' "$LOG"
check "test-fallback restores by UUID, not by name" "connection up uuid $UUID_HOME" "$LOG"
check "test-fallback logs nmcli and ip state" 'inet 10.42.0.1/24' "$WORK/fallback.log"
check "test-fallback logs iw state" 'type AP' "$WORK/fallback.log"
if grep -q 'hotspot-up' "$STATE/events" && grep -q 'hotspot-down' "$STATE/events"; then ok "hotspot cycled down again"; else bad "hotspot not cycled"; fi
if grep -q 'client-up-uuid' "$STATE/events"; then ok "previous client restored"; else bad "previous client not restored"; fi
if awk '/hotspot-down/{d=1} /client-up-uuid/ && !d {exit 1}' "$STATE/events"; then
	ok "restore happens after the hotspot is down"
else
	bad "restore order wrong"
fi

echo "== test-fallback captures a colon-SSID client by UUID =="
: >"$LOG"
: >"$STATE/events"
printf -- '%s:wlan0:Home:Wifi\n' "$UUID_COLON" >"$STATE/active"
PATH="$BIN:$PATH" "$SCRIPT" test-fallback --seconds 1 --log "$WORK/fallback.log" >"$WORK/r.out" 2>&1 ||
	bad "test-fallback with colon SSID failed"
check "colon-SSID client restored via its UUID" "connection up uuid $UUID_COLON" "$LOG"
check_not "never restored via the colon-broken name" 'connection up Home:Wifi' "$LOG"
printf -- '%s:wlan0:HomeWifi\n' "$UUID_HOME" >"$STATE/active"

echo "== test-fallback restores even on SIGTERM =="
: >"$STATE/events"
PATH="$BIN:$PATH" "$SCRIPT" test-fallback --seconds 30 --log "$WORK/fallback.log" >"$WORK/r.out" 2>&1 &
pid=$!
sleep 1
kill -TERM "$pid"
wait "$pid" && bad "SIGTERM run reported success" || ok "SIGTERM run exits non-zero"
if grep -q 'hotspot-down' "$STATE/events" && grep -q 'client-up-uuid' "$STATE/events"; then
	ok "SIGTERM still brought the hotspot down and restored the client"
else
	bad "SIGTERM left the hotspot up or the client down"
fi

echo "== test-fallback survives SIGHUP (dropped SSH session) =="
: >"$STATE/events"
PATH="$BIN:$PATH" "$SCRIPT" test-fallback --seconds 10 --log "$WORK/fallback.log" >"$WORK/r.out" 2>&1 &
pid=$!
sleep 1
kill -HUP "$pid"
sleep 2
if kill -0 "$pid" 2>/dev/null; then
	ok "SIGHUP does not kill the fallback test"
else
	bad "SIGHUP killed the fallback test"
fi
kill -TERM "$pid"
wait "$pid" 2>/dev/null || true
if grep -q 'hotspot-down' "$STATE/events" && grep -q 'client-up-uuid' "$STATE/events"; then
	ok "post-HUP teardown still restored the client"
else
	bad "post-HUP teardown lost the client"
fi

echo "== a failed restore is reported, not hidden =="
: >"$STATE/events"
: >"$LOG"
touch "$STATE/restore-fails"
if PATH="$BIN:$PATH" "$SCRIPT" test-fallback --seconds 1 --log "$WORK/fallback.log" >"$WORK/r.out" 2>&1; then
	bad "failed restore reported success"
else
	ok "failed restore exits non-zero"
fi
check "failure is explained on stderr" 'failed to restore the previous Wi-Fi connection' "$WORK/r.out"
check "failure is logged" 'FAILED to restore the previous Wi-Fi' "$WORK/fallback.log"
rm -f "$STATE/restore-fails"

echo "== test-fallback without a previous client reconnects the device =="
: >"$STATE/active"
: >"$STATE/events"
PATH="$BIN:$PATH" "$SCRIPT" test-fallback --seconds 1 --log "$WORK/fallback.log" >"$WORK/r.out" 2>&1 ||
	bad "test-fallback without client failed"
check "no client: reconnects the device instead" 'dev-connect' "$STATE/events"

echo
echo "passed $pass, failed $fail"
[ "$fail" -eq 0 ]
