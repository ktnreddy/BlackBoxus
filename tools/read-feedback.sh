#!/usr/bin/env bash
# Prints the feedback sent from the apps (spec section 12.6), newest first.
# Usage: tools/read-feedback.sh [days]   (default 30)
# Needs CLOUDFLARE_API_TOKEN and CLOUDFLARE_ACCOUNT_ID in the environment,
# the same token the deploy uses. Reads only; changes nothing.
set -euo pipefail
days=${1:-30}
if ! [[ $days =~ ^[0-9]+$ ]]; then
  echo "Usage: $0 [days]" >&2
  exit 2
fi
since=$(( ($(date +%s) - days * 86400) * 1000 ))
cd "$(dirname "$0")/../crates/server-worker"
npx wrangler d1 execute blackboxus-apac --remote --json --command \
  "SELECT datetime(created_ms / 1000, 'unixepoch') AS sent, kind, device, message
   FROM feedback WHERE created_ms > $since ORDER BY created_ms DESC" |
  jq -r '.[0].results[] | "\(.sent) UTC · \(.kind) · \(.device)\n\(.message)\n"'
