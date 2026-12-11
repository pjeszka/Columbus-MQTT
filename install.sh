#!/bin/sh
set -eu

cd "$(dirname "$0")"
docker compose version >/dev/null

case "${1:-}" in
    '')
        env_file=.env
        set -- -f compose.yaml
        ;;
    --demo)
        env_file=.env.demo
        set -- -p columbus-mqtt-demo -f compose.yaml -f compose.demo.yaml
        ;;
    *)
        printf 'Usage: %s [--demo]\n' "$0" >&2
        exit 1
        ;;
esac

printf 'UI port [18088]: '
IFS= read -r port
port=${port:-18088}
case "$port" in
    *[!0-9]*|0*|??????*)
        printf 'Enter a port between 1 and 65535 without leading zeros.\n' >&2
        exit 1
        ;;
esac
if [ "$port" -gt 65535 ]; then
    printf 'Enter a port between 1 and 65535 without leading zeros.\n' >&2
    exit 1
fi

config=$(mktemp "${env_file}.XXXXXX")
trap 'rm -f "$config"' EXIT
if [ -f "$env_file" ]; then
    awk '!/^[[:space:]]*(export[[:space:]]+)?UI_PORT([[:space:]]*=|[[:space:]]*$)/' "$env_file" > "$config"
fi
printf 'UI_PORT=%s\n' "$port" >> "$config"
mv "$config" "$env_file"

unset UI_PORT
docker compose --env-file "$env_file" "$@" up -d --build --wait
docker compose --env-file "$env_file" "$@" port app 8080
