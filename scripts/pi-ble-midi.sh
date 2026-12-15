#!/usr/bin/env bash
# T-028 step 6: BlueZ BLE MIDI helper for the Raspberry Pi 3.
#
#   scripts/pi-ble-midi.sh setup [--name NAME]
#   scripts/pi-ble-midi.sh status
#   scripts/pi-ble-midi.sh scan [--seconds N]
#   scripts/pi-ble-midi.sh pair MAC
#
# `setup` unblocks Bluetooth, enables BlueZ's AutoEnable policy (so BLE MIDI
# keyboards reconnect after reboot), optionally names the adapter, restarts
# bluetooth.service and shows the result. `pair` trusts, pairs and connects a
# BLE MIDI keyboard in Central mode so its ALSA sequencer port appears; the
# standalone binary acts as the BLE MIDI Peripheral by itself (ble_bluez.rs).

set -euo pipefail

# The standalone binary runs as the peripheral; this file is BlueZ's config.
BLUETOOTH_CONF="${BLUETOOTH_CONF:-/etc/bluetooth/main.conf}"

die() { echo "pi-ble-midi: $*" >&2; exit 1; }

usage() {
	cat >&2 <<EOF
usage: scripts/pi-ble-midi.sh COMMAND [ARGS]

commands:
  setup [--name NAME]   unblock Bluetooth, set AutoEnable=true (and the
                         adapter Name) in $BLUETOOTH_CONF, restart
                         bluetooth.service, show the adapter
  status                show rfkill, bluetooth.service, adapter, paired
                         devices and ALSA sequencer ports
  scan [--seconds N]     discover nearby BLE devices (default 10 s)
  pair MAC              trust, pair and connect a BLE MIDI keyboard
                         (MAC as AA:BB:CC:DD:EE:FF), then list ALSA ports
EOF
}

# rfkill lives in /usr/sbin on Raspberry Pi OS, which is not always on PATH;
# RFKILL overrides the lookup (used by the test script).
rfkill_bin() {
	if [ -n "${RFKILL:-}" ]; then
		echo "$RFKILL"
	elif [ -x /usr/sbin/rfkill ]; then
		echo /usr/sbin/rfkill
	elif command -v rfkill >/dev/null 2>&1; then
		command -v rfkill
	else
		die "rfkill not found (install rfkill)"
	fi
}

# Idempotently sets SECTION's KEY to VALUE in $BLUETOOTH_CONF. Replaces a
# commented or differently-valued line inside the section, drops any further
# duplicates of the key in that section (a file may carry both a commented
# `#AutoEnable=true` and a live `AutoEnable=false`), appends the key to the
# section, or adds the whole section; every other line is preserved.
set_conf_key() { # set_conf_key SECTION KEY VALUE
	local section="$1" key="$2" value="$3" tmp
	tmp=$(mktemp)
	# A missing section is appended first, so the awk pass only edits keys.
	if ! grep -q "^\[$section\]" "$BLUETOOTH_CONF" 2>/dev/null; then
		{
			if [ -e "$BLUETOOTH_CONF" ]; then
				cat "$BLUETOOTH_CONF"
			fi
			printf '\n[%s]\n' "$section"
		} >"$tmp"
	else
		cat "$BLUETOOTH_CONF" >"$tmp"
	fi
	awk -v section="$section" -v key="$key" -v line="$key = $value" '
		BEGIN { in_section = 0; found = 0 }
		/^\[/ {
			if (in_section && !found) { print line; found = 1 }
			in_section = ($0 == "[" section "]")
			print
			next
		}
		in_section && $0 ~ "^[[:space:]]*#?[[:space:]]*" key "[[:space:]]*=" {
			# First match becomes the setting; later duplicates are dropped.
			if (!found) { print line; found = 1 }
			next
		}
		{ print }
		END { if (in_section && !found) print line }
	' "$tmp" >"$tmp.new"
	cat "$tmp.new" >"$BLUETOOTH_CONF"
	rm -f "$tmp" "$tmp.new"
}

cmd_setup() {
	local name=""
	while [ $# -gt 0 ]; do
		case "$1" in
			--name)
				[ $# -ge 2 ] || die "--name needs a value"
				name="$2"
				shift 2
				;;
			*) die "unknown setup option $1" ;;
		esac	done
	local rfkill
	rfkill=$(rfkill_bin)
	"$rfkill" unblock bluetooth
	set_conf_key Policy AutoEnable true
	# BlueZ 5.82 on Raspberry Pi OS defaults to Pairable: no, which causes
	# phones/PCs initiating BLE SMP pairing to fail with "Pairing not supported".
	set_conf_key General PairableTimeout 0
	if [ -n "$name" ]; then
		set_conf_key General Name "$name"
	fi
	echo "updated $BLUETOOTH_CONF (AutoEnable=true, PairableTimeout=0$(if [ -n "$name" ]; then printf ', Name=%s' "$name"; fi))"
	systemctl restart bluetooth.service
	bluetoothctl power on
	bluetoothctl pairable on
	# `bluetoothctl show` must succeed afterwards; its output is the report.
	bluetoothctl show
}

cmd_status() {
	local rfkill
	rfkill=$(rfkill_bin)
	echo "== rfkill =="
	"$rfkill" list bluetooth || true
	echo "== bluetooth.service =="
	systemctl is-active bluetooth || true
	echo "== adapter =="
	bluetoothctl show || true
	echo "== paired devices =="
	bluetoothctl devices Paired || true
	echo "== ALSA sequencer ports =="
	aconnect -l || true
}

cmd_scan() {
	local seconds=10
	while [ $# -gt 0 ]; do
		case "$1" in
			--seconds)
				[ $# -ge 2 ] || die "--seconds needs a value"
				seconds="$2"
				shift 2
				;;
			*) die "unknown scan option $1" ;;
		esac	done
	bluetoothctl --timeout "$seconds" scan le
}

cmd_pair() {
	[ $# -eq 1 ] || die "usage: pi-ble-midi.sh pair MAC"
	local mac="$1"
	if ! [[ $mac =~ ^([0-9A-Fa-f]{2}:){5}[0-9A-Fa-f]{2}$ ]]; then
		die "invalid MAC address '$mac' (expected AA:BB:CC:DD:EE:FF)"
	fi
	bluetoothctl trust "$mac"
	# Headless: no terminal to confirm pairing in, so register a
	# NoInputNoOutput agent that accepts without interaction.
	bluetoothctl --agent NoInputNoOutput pair "$mac"
	bluetoothctl connect "$mac"
	echo "== ALSA sequencer ports =="
	aconnect -l
}

case "${1:-}" in
	setup) shift && cmd_setup "$@" ;;
	status) cmd_status ;;
	scan) shift && cmd_scan "$@" ;;
	pair) shift && cmd_pair "$@" ;;
	--help | -h | help) usage ;;
	"") usage && die "no command given" ;;
	*) die "unknown command $1 (try --help)" ;;
esac
