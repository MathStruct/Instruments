#!/usr/bin/env bash
# T-052: log the Pi's ARM clock, temperature and throttling state while a command runs.
#
#   scripts/pi-clock-log.sh LOGFILE COMMAND [ARGS...]
#
# Samples `vcgencmd measure_clock arm`, `measure_temp` and `get_throttled` before the command,
# every 30 s while it runs, and after it, appending to LOGFILE. Each sample is one line:
#
#   2026-12-06T10:00:00+00:00 clock=1200000000 temp=42.9'C throttled=0x0
#
# At the end a summary line reports the lowest clock seen and any non-zero throttled value, so
# a run's validity (T-052 part A step 1: 1.2 GHz, unthrottled) can be checked at a glance.

set -u

if [ "$#" -lt 2 ]; then
	echo "usage: $0 LOGFILE COMMAND [ARGS...]" >&2
	exit 2
fi

log="$1"
shift

mkdir -p "$(dirname "$log")"

sample() {
	# clock first: it is the number the run's validity is judged on
	printf '%s clock=%s temp=%s throttled=%s\n' \
		"$(date -Is)" \
		"$(vcgencmd measure_clock arm | sed 's/^frequency([0-9]*)=//')" \
		"$(vcgencmd measure_temp | cut -d= -f2)" \
		"$(vcgencmd get_throttled | cut -d= -f2)"
}

{
	echo "# pi-clock-log start $(date -Is) governor=$(cat /sys/devices/system/cpu/cpu0/cpufreq/scaling_governor 2>/dev/null || echo '?') cmd=[$*]"
	sample
} >>"$log"

( while sleep 30; do sample >>"$log"; done ) &
loop=$!

"$@"
status=$?

kill "$loop" 2>/dev/null
wait "$loop" 2>/dev/null

{
	sample
	echo "# pi-clock-log end $(date -Is) exit=$status"
	# lowest clock seen and every distinct throttled value
	awk -F'[= ]' '
		/clock=/ { if ($3 < min || !seen) { min = $3; seen = 1 } if ($7 != "0x0") t[$7] = 1 }
		END {
			printf "# summary min_clock=%s throttled_nonzero=", (seen ? min : "?");
			n = 0; for (v in t) { printf "%s%s", (n ? "," : ""), v; n++ }
			print (n ? "" : "none")
		}' "$log"
} >>"$log"

exit "$status"
