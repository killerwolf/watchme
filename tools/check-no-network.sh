#!/bin/sh
# Fails when a built WatchMe binary links anything that opens a connection.
#   tools/check-no-network.sh src-tauri/target/release/watchme
set -eu
binary=$1

symbols=$(nm -u "$binary")
[ -n "$symbols" ] || { echo "no symbols read from $binary" >&2; exit 1; }
if echo "$symbols" | grep -E '_(socket|socketpair|connect|connectx|bind|listen|accept|getaddrinfo|gethostbyname|res_query|sendto|recvfrom|nw_[a-z_]+)$|SSL|CFNetwork|NSURLSession|NSURLConnection|CFSocket|CFStreamCreatePair'; then
  echo "$binary uses the network symbols above" >&2
  exit 1
fi
if otool -L "$binary" | grep -E 'CFNetwork|/Network\.framework|libssl|libcurl'; then
  echo "$binary links the network libraries above" >&2
  exit 1
fi
echo "$binary: no network symbol"
