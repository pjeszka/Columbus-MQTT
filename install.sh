#!/bin/sh
set -eu

cd "$(dirname "$0")"
docker compose version >/dev/null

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

config=$(mktemp .env.XXXXXX)
trap 'rm -f "$config"' EXIT
if [ -f .env ]; then
    awk '!/^[[:space:]]*(export[[:space:]]+)?UI_PORT([[:space:]]*=|[[:space:]]*$)/' .env > "$config"
fi
printf 'UI_PORT=%s\n' "$port" >> "$config"
mv "$config" .env

unset UI_PORT
docker compose up -d --build --wait
docker compose port app 8080
