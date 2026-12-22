#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
mkdir -p target/web
cp web/index.html web/*.mjs web/style.css examples/trace.mjs \
  target/wasm32-unknown-unknown/release/jqtrace.wasm target/web/
