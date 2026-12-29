#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

PROFILE_FLAG="--release"
if [[ "${DEV:-0}" == "1" ]]; then
  PROFILE_FLAG="--dev"
fi

echo "==> Building s2-wasm (${PROFILE_FLAG})..."
wasm-pack build crates/s2-wasm \
  --target web \
  --out-dir ../../web/src/wasm-pkg \
  "$PROFILE_FLAG"

rm -f web/src/wasm-pkg/.gitignore

echo "==> Building web frontend..."
npm --prefix web run build

echo "==> Running Zero-Leak Hygiene Check on workspace and web/dist..."
./scripts/hygiene-check.sh
