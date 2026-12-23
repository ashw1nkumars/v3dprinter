#!/usr/bin/env bash
# Export examples/quad-frame.v3d to STL and upload it to a running kingen-aero.
# Does not start or stop anything: if the server is not reachable it says so and exits non-zero.
#   KINGEN_URL  base URL of kingen-aero (default http://localhost:8010)
#   V3D         path of the v3d binary (default: target/release/v3d, built if missing)
set -euo pipefail
cd "$(dirname "$0")/.."
url="${KINGEN_URL:-http://localhost:8010}"
bin="${V3D:-${CARGO_TARGET_DIR:-target}/release/v3d}"
if [ ! -x "$bin" ]; then
  cargo build --release -p v3d-cli >/dev/null
fi

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
stl="$tmp/quad-frame.stl"
"$bin" export examples/quad-frame.v3d -o "$stl"

set +e
status=$(curl -sS --max-time 60 -o "$tmp/response" -w '%{http_code}' -F "file=@$stl" "$url/api/designs/upload" 2>"$tmp/curl-error")
code=$?
set -e
if [ "$code" -ne 0 ]; then
  echo "kingen-aero is not reachable at $url ($(tr -d '\n' < "$tmp/curl-error"))" >&2
  exit 1
fi
echo "HTTP $status"
cat "$tmp/response"; echo
case "$status" in
  2??) ;;
  *) echo "kingen-aero rejected the upload" >&2; exit 1 ;;
esac
