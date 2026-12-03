#!/bin/sh
# Rewrites test/fixtures/javascript.json from JavaScriptCore (macOS only).
cd "$(dirname "$0")/.." || exit 1
osascript -l JavaScript tools/record-fixtures.js > test/fixtures/javascript.json
