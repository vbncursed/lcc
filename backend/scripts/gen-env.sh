#!/usr/bin/env bash
# Creates backend/.env from .env.example with a fresh Ed25519 signing key and a
# random Postgres, Redis and first-admin passwords (COOKIE_SECURE=false for local HTTP). Refuses to overwrite an existing .env.
set -euo pipefail

backend_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
example="$backend_dir/.env.example"
target="$backend_dir/.env"

if [[ -e "$target" ]]; then
    echo "refusing to overwrite existing $target" >&2
    exit 1
fi
command -v openssl >/dev/null || { echo "openssl is required" >&2; exit 1; }

umask 077
workdir="$(mktemp -d)"
trap 'rm -rf "$workdir"' EXIT

key_file="$workdir/key.pem"
openssl genpkey -algorithm ed25519 -out "$key_file"
key_pem="$(cat "$key_file")"
pg_password="$(openssl rand -hex 24)"
redis_password="$(openssl rand -hex 24)"
admin_password="$(openssl rand -hex 12)" # 24 characters

# Copy the example up to the placeholder key block (always the last section of
# .env.example), substituting the Postgres password.
awk -v pw="$pg_password" -v rpw="$redis_password" -v apw="$admin_password" '
    /^POSTGRES_PASSWORD=/ { print "POSTGRES_PASSWORD=" pw; next }
    /^REDIS_PASSWORD=/ { print "REDIS_PASSWORD=" rpw; next }
    /^ADMIN_EMAIL=/ { print "ADMIN_EMAIL=admin@example.com"; next }
    /^ADMIN_PASSWORD=/ { print "ADMIN_PASSWORD=" apw; next }
    /^COOKIE_SECURE=/ { print "COOKIE_SECURE=false"; next }
    /^AUTH_SIGNING_KEY_PEM=/ { exit }
    { print }
' "$example" > "$workdir/env"

# The real key goes in double quotes with genuine newlines (verified against
# docker compose's dotenv parser), then the import section of the example.
{
    printf 'AUTH_SIGNING_KEY_PEM="%s"\n\n' "$key_pem"
    awk '/^# --- Catalog import/ { p = 1 } p' "$example"
} >> "$workdir/env"

mv "$workdir/env" "$target"
echo "wrote $target (contains secrets; do not commit)"
