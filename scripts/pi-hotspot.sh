#!/usr/bin/env bash
# T-028 step 5: NetworkManager Wi-Fi hotspot fallback on the Pi 3.
#
#   scripts/pi-hotspot.sh install [--psk PASS] [--ssid NAME] [--iface IFACE]
#                                        [--ip CIDR] [--priority N] [--name PROFILE]
#   scripts/pi-hotspot.sh up | down [--wifi CON] | status | uninstall
#   scripts/pi-hotspot.sh test-fallback [--seconds N] [--log FILE]
#
# Manages a Wi-Fi access-point profile whose autoconnect priority (-100) is
# below every normal client profile, so the Pi stays on the house Wi-Fi while
# it can and falls back to its own hotspot when it cannot. `dnsmasq-base`
# (pulled by NetworkManager's `ipv4.method shared`) provides DHCP for the
# hotspot clients.

set -euo pipefail

PROFILE="instruments-hotspot"
SSID="Instruments-Pi"
IFACE="wlan0"
IP_CIDR="10.42.0.1/24"
PRIORITY="-100"

die() { echo "pi-hotspot: $*" >&2; exit 1; }

# iw lives in /usr/sbin on Raspberry Pi OS, which is not always on non-root PATH.
iw_bin() {
	if command -v iw >/dev/null 2>&1; then
		command -v iw
	elif [ -x /usr/sbin/iw ]; then
		echo /usr/sbin/iw
	fi
}

usage() {
	cat >&2 <<EOF
usage: scripts/pi-hotspot.sh COMMAND [ARGS]

commands:
  install [--psk PASS] [--ssid NAME] [--iface IFACE]
          [--ip CIDR] [--priority N] [--name PROFILE]
                            create or update the hotspot profile
                             (PSK also via INSTRUMENTS_HOTSPOT_PSK;
                             defaults: $SSID / $IFACE / $IP_CIDR / $PRIORITY / $PROFILE)
  up                        activate the hotspot
  down [--wifi CON]         deactivate the hotspot and reconnect a client
                             profile (or scan-connect $IFACE)
  status                    show connection, hotspot and station state
  test-fallback [--seconds N] [--log FILE]
                            switch to the hotspot, log radio and IP state,
                            then always restore the previous client connection
                             (total N seconds, default 15)
  uninstall                 delete the hotspot profile
EOF
}

validate_psk() {
	# Newlines first: command substitution strips trailing ones, so an
	# explicit case check is the only reliable way to catch them.
	case "$1" in
		*$'\n'*) die "PSK must not contain a newline" ;;
	esac
	if [ "${#1}" -lt 8 ] || [ "${#1}" -gt 63 ]; then
		die "PSK must be 8..63 characters"
	fi
	# Bytewise check: printable ASCII only. Bytes == characters rules out
	# multibyte UTF-8; keeping every byte in ' -~' rules out tabs and other
	# control bytes.
	local bytes cleaned
	bytes=$(printf '%s' "$1" | LC_ALL=C wc -c)
	cleaned=$(printf '%s' "$1" | LC_ALL=C tr -cd ' -~')
	if [ "$bytes" -ne "${#1}" ] || [ "$bytes" -ne "${#cleaned}" ]; then
		die "PSK must be printable ASCII without control characters"
	fi
}

# The hotspot properties, in nmcli's short-alias spelling, stored into the
# caller's array. An array (not a string): a PSK with spaces or glob
# characters must reach nmcli as one intact argument.
hotspot_props() { # hotspot_props OUT_ARRAY
	local -n out="$1"
	out=(
		wifi.mode ap
		wifi.band bg
		ipv4.method shared
		ipv4.addresses "$IP_CIDR"
		ipv6.method ignore
		wifi-sec.key-mgmt wpa-psk
		wifi-sec.proto rsn
		wifi-sec.pairwise ccmp
		wifi-sec.group ccmp
		wifi-sec.psk "$PSK"
		connection.autoconnect yes
		connection.autoconnect-priority "$PRIORITY"
	)
}

cmd_install() {
	local psk=""
	while [ $# -gt 0 ]; do
		case "$1" in
			--psk)
				[ $# -ge 2 ] || die "--psk needs a value"
				psk="$2"
				shift 2
				;;
			--ssid)
				[ $# -ge 2 ] || die "--ssid needs a value"
				SSID="$2"
				shift 2
				;;
			--iface)
				[ $# -ge 2 ] || die "--iface needs a value"
				IFACE="$2"
				shift 2
				;;
			--ip)
				[ $# -ge 2 ] || die "--ip needs a value"
				IP_CIDR="$2"
				shift 2
				;;
			--priority)
				[ $# -ge 2 ] || die "--priority needs a value"
				PRIORITY="$2"
				shift 2
				;;
			--name)
				[ $# -ge 2 ] || die "--name needs a value"
				PROFILE="$2"
				shift 2
				;;
			*) die "unknown install option $1" ;;
		esac
	done
	[ -n "$psk" ] || psk="${INSTRUMENTS_HOTSPOT_PSK:-}"
	[ -n "$psk" ] || die "pass --psk PASS or set INSTRUMENTS_HOTSPOT_PSK"
	validate_psk "$psk"
	PSK="$psk"
	local -a props
	hotspot_props props
	if nmcli connection show "$PROFILE" >/dev/null 2>&1; then
		# Idempotent: an existing profile is only modified.
		nmcli connection modify "$PROFILE" "${props[@]}"
		echo "updated hotspot profile $PROFILE"
	else
		nmcli connection add type wifi ifname "$IFACE" con-name "$PROFILE" ssid "$SSID" "${props[@]}"
		echo "created hotspot profile $PROFILE ($SSID on $IFACE, $IP_CIDR)"
	fi
	# A client profile at or below the hotspot's priority would let the
	# hotspot win over the house Wi-Fi: warn so it gets fixed once, here.
	# Priorities and types contain no ':', but profile names may, so the
	# name is read with substr() instead of a field split.
	nmcli -t -f AUTOCONNECT-PRIORITY,TYPE,NAME connection show |
		awk -F: -v hotspot="$PROFILE" -v min="$PRIORITY" '
			$2 == "802-11-wireless" {
				name = substr($0, length($1) + length($2) + 3)
				if (name == hotspot) next
				priority = ($1 == "" ? 0 : $1)
				if (priority <= min)
					printf "warning: client profile %s has autoconnect-priority %d <= hotspot %d; the hotspot can outrank it\n", name, priority, min > "/dev/stderr"
			}'
}

cmd_up() {
	nmcli connection up "$PROFILE"
}

cmd_down() {
	local wifi=""
	while [ $# -gt 0 ]; do
		case "$1" in
			--wifi)
				[ $# -ge 2 ] || die "--wifi needs a value"
				wifi="$2"
				shift 2
				;;
			*) die "unknown down option $1" ;;
		esac
	done
	nmcli connection down "$PROFILE"
	if [ -n "$wifi" ]; then
		nmcli connection up "$wifi"
	else
		nmcli device connect "$IFACE"
	fi
}

cmd_status() {
	echo "== active connection on $IFACE =="
	# Exact match on the device field, so p2p-dev-wlan0 or wlan00 never
	# match wlan0; the name is read with substr() because SSIDs may
	# contain ':'.
	nmcli -t -f DEVICE,NAME connection show --active 2>/dev/null |
		awk -F: -v dev="$IFACE" '
			$1 == dev { print substr($0, length($1) + 2); found = 1 }
			END { if (!found) print "none" }' || true
	echo "== hotspot profile $PROFILE =="
	echo "priority: $(nmcli -g connection.autoconnect-priority connection show "$PROFILE")"
	echo "ssid: $(nmcli -g 802-11-wireless.ssid connection show "$PROFILE")"
	echo "ip: $(nmcli -g ipv4.addresses connection show "$PROFILE")"
	local iw
	iw=$(iw_bin)
	if [ -n "$iw" ]; then
		echo "== iw dev $IFACE info =="
		"$iw" dev "$IFACE" info || true
		echo "== stations =="
		"$iw" dev "$IFACE" station dump || true
	fi
}

# The UUID of the client connection currently active on $IFACE, if any
# (never the hotspot). UUIDs and device names never contain ':', but the
# connection NAME may, so the name is read with substr().
active_client_uuid() {
	nmcli -t -f UUID,DEVICE,NAME connection show --active 2>/dev/null |
		awk -F: -v dev="$IFACE" -v hotspot="$PROFILE" '
			$2 == dev && substr($0, length($1) + length($2) + 3) != hotspot {
				print $1; exit
			}' || true
}

log_state() {
	echo "# $(date -Is)"
	nmcli device show "$IFACE" 2>&1 || true
	ip addr show "$IFACE" 2>&1 || true
	local iw
	iw=$(iw_bin)
	if [ -n "$iw" ]; then
		"$iw" dev "$IFACE" info 2>&1 || true
	fi
}

cmd_test_fallback() {
	local seconds=15 log=/tmp/pi-hotspot-test.log
	while [ $# -gt 0 ]; do
		case "$1" in
			--seconds)
				[ $# -ge 2 ] || die "--seconds needs a value"
				seconds="$2"
				shift 2
				;;
			--log)
				[ $# -ge 2 ] || die "--log needs a value"
				log="$2"
				shift 2
				;;
			*) die "unknown test-fallback option $1" ;;
		esac
	done
	local previous
	previous=$(active_client_uuid)
	# The EXIT trap runs after this function's locals are gone, so the
	# UUID to restore and the log travel in globals.
	RESTORE_UUID="$previous"
	RESTORE_LOG="$log"
	mkdir -p "$(dirname "$log")"
	# The restore must also happen on Ctrl-C or kill: EXIT runs it once.
	# A restore failure must NOT be hidden: the whole point of the test is
	# that the Pi ends up back on the house Wi-Fi.
	cleanup() {
		nmcli connection down "$PROFILE" >/dev/null 2>&1 || true
		local restore_rc=0
		if [ -n "$RESTORE_UUID" ]; then
			nmcli connection up uuid "$RESTORE_UUID" || restore_rc=$?
		else
			nmcli device connect "$IFACE" || restore_rc=$?
		fi
		if [ "$restore_rc" -ne 0 ]; then
			echo "# pi-hotspot test-fallback FAILED to restore the previous Wi-Fi (rc=$restore_rc) $(date -Is)" >>"$RESTORE_LOG"
			echo "pi-hotspot: failed to restore the previous Wi-Fi connection (rc=$restore_rc)" >&2
			exit 1
		fi
	}
	trap cleanup EXIT
	# An SSH session over Wi-Fi dies when $IFACE switches to AP mode;
	# the fallback timer must survive that and still restore.
	trap '' HUP
	trap 'exit 130' INT TERM
	echo "# pi-hotspot test-fallback start $(date -Is) restore_uuid=[$previous]" >>"$log"
	nmcli connection up "$PROFILE"
	# Give the AP up to 5 s to reach the connected state before logging.
	local waited=0
	while [ "$waited" -lt 5 ]; do
		case "$(nmcli -g GENERAL.STATE device show "$IFACE" 2>/dev/null || true)" in
			*connected*) break ;;
		esac
		sleep 1
		waited=$((waited + 1))
	done
	log_state >>"$log"
	if [ "$seconds" -gt "$waited" ]; then
		sleep $((seconds - waited))
	fi
	log_state >>"$log"
	# Normal exit: the EXIT trap brings the hotspot down and restores the
	# client connection.
	echo "# pi-hotspot test-fallback end $(date -Is)" >>"$log"
}

cmd_uninstall() {
	if nmcli connection show "$PROFILE" >/dev/null 2>&1; then
		nmcli connection delete "$PROFILE"
		echo "deleted hotspot profile $PROFILE"
	else
		echo "no hotspot profile $PROFILE to delete"
	fi
}

case "${1:-}" in
	install) shift && cmd_install "$@" ;;
	up) cmd_up ;;
	down) shift && cmd_down "$@" ;;
	status) cmd_status ;;
	test-fallback) shift && cmd_test_fallback "$@" ;;
	uninstall) cmd_uninstall ;;
	--help | -h | help) usage ;;
	"") usage && die "no command given" ;;
	*) die "unknown command $1 (try --help)" ;;
esac
