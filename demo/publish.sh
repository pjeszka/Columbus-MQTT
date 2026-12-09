#!/bin/sh
set -eu

publish() {
    mosquitto_pub -h "${MQTT_HOST:-mqtt}" -q 1 "$@"
}

sequence=0
while true; do
    sequence=$((sequence + 1))
    timestamp=$(date -u '+%Y-%m-%dT%H:%M:%SZ')
    temp=$((21 + sequence % 6))
    humidity=$((54 + sequence % 13))
    demand=$((370 + sequence % 28))

    publish -r -t campus/greenhouse/temperature -m "$(printf '{"sensor":"gh-01","value":%d.%d,"unit":"°C","timestamp":"%s"}' "$temp" "$((sequence % 10))" "$timestamp")"
    publish -r -t campus/greenhouse/humidity -m "$(printf '{"sensor":"gh-02","value":%d,"unit":"%%"}' "$humidity")"
    publish -r -t campus/greenhouse/soil-moisture -m "$(printf '{"sensor":"gh-03","value":%d,"unit":"%%"}' "$((36 + sequence % 7))")"
    publish -r -t campus/roof/irradiance -m "$(printf '{"value":%d,"unit":"W/m²"}' "$((620 + sequence % 47))")"
    publish -r -t campus/utility/power -m "$(printf '{"value":%d,"unit":"W"}' "$demand")"
    if [ "$((sequence % 10))" -eq 1 ]; then
        publish -r -t campus/greenhouse/status -m '{"online":true,"controller":"greenhouse-01"}'
        publish -r -t campus/roof/status -m '{"online":true,"controller":"roof-01"}'
        publish -r -t campus/utility/status -m '{"online":true,"controller":"utility-01"}'
    fi
    sleep "${MQTT_PUBLISH_INTERVAL:-4}"
done
