#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

# Forbidden proprietary file extensions (case-insensitive regex)
FORBIDDEN_EXT_REGEX='\.(wld|swd|lst|bob|lbm|bbm|dat|idx|rtx|ger|exe|sam|sng|gog|ins|smk|fnt|vmc|mdi|dig|opl)$'

# Construct forbidden path/asset tokens dynamically so this script itself contains zero literal paths.
TOK_USER_HOME="/home/""steven"
TOK_HEROIC="Games/""Heroic"
TOK_GOLD_DIR="The Settlers 2 ""GOLD"
TOK_GOG_IMG="SETTLERS2.""gog"
TOK_GOG_ID="goggame-""1207658786"
FORBIDDEN_CONTENT_REGEX="(${TOK_USER_HOME}|${TOK_HEROIC}|${TOK_GOLD_DIR}|${TOK_GOG_IMG}|${TOK_GOG_ID})"

scan_directory() {
  local dir="$1"
  local label="$2"
  if [[ ! -d "$dir" ]]; then
    return 0
  fi

  local bad_files
  bad_files="$(find "$dir" \
    -path "$dir/.git" -prune -o \
    -path "$dir/target" -prune -o \
    -path "$dir/web/node_modules" -prune -o \
    -path "$dir/web/test-results" -prune -o \
    -path "$dir/web/playwright-report" -prune -o \
    -type f -print | grep -iE "$FORBIDDEN_EXT_REGEX" || true)"

  if [[ -n "$bad_files" ]]; then
    echo "[HYGIENE FAIL] Forbidden proprietary file extension detected in ${label}:" >&2
    echo "$bad_files" >&2
    return 1
  fi

  local bad_content
  bad_content="$(grep -RInE \
    --exclude-dir=.git \
    --exclude-dir=target \
    --exclude-dir=node_modules \
    --exclude-dir=test-results \
    --exclude-dir=playwright-report \
    "$FORBIDDEN_CONTENT_REGEX" "$dir" || true)"

  if [[ -n "$bad_content" ]]; then
    echo "[HYGIENE FAIL] Forbidden local system path or proprietary marker detected in ${label}:" >&2
    echo "$bad_content" >&2
    return 1
  fi

  return 0
}

run_self_test() {
  local tmp_dir
  tmp_dir="$(mktemp -d)"
  trap 'rm -rf "$tmp_dir"' RETURN

  # 1. Clean directory must pass
  mkdir -p "$tmp_dir/clean"
  echo "fn main() {}" > "$tmp_dir/clean/lib.rs"
  if ! scan_directory "$tmp_dir/clean" "self-test-clean"; then
    echo "[HYGIENE SELF-TEST FAIL] Clean directory failed hygiene scan" >&2
    return 1
  fi

  # 2. Proprietary extension must fail
  mkdir -p "$tmp_dir/bad_ext"
  echo "dummy" > "$tmp_dir/bad_ext/MISS200.WLD"
  if scan_directory "$tmp_dir/bad_ext" "self-test-ext" 2>/dev/null; then
    echo "[HYGIENE SELF-TEST FAIL] Proprietary .WLD extension was not caught!" >&2
    return 1
  fi

  # 3. Local system path leak must fail
  mkdir -p "$tmp_dir/bad_path"
  printf 'const LEAK: &str = "%s/foo";\n' "$TOK_USER_HOME" > "$tmp_dir/bad_path/leak.rs"
  if scan_directory "$tmp_dir/bad_path" "self-test-path" 2>/dev/null; then
    echo "[HYGIENE SELF-TEST FAIL] Forbidden local system path was not caught!" >&2
    return 1
  fi

  echo "[HYGIENE SELF-TEST OK] Contamination detection verified."
}

if [[ "${1:-}" == "--self-test" ]]; then
  run_self_test
  exit 0
fi

if [[ "${1:-}" == "--scan-dir" ]]; then
  scan_directory "${2:?Missing directory path}" "custom-dir"
  echo "[HYGIENE OK] Directory clean."
  exit 0
fi

# Full repository, git index, git commit history, and web/dist check
scan_directory "$ROOT_DIR" "workspace"

if [[ -d "$ROOT_DIR/web/dist" ]]; then
  scan_directory "$ROOT_DIR/web/dist" "web/dist"
fi

if git -C "$ROOT_DIR" rev-parse --is-inside-work-tree >/dev/null 2>&1; then
  tracked_bad="$(git -C "$ROOT_DIR" ls-files | grep -iE "$FORBIDDEN_EXT_REGEX" || true)"
  if [[ -n "$tracked_bad" ]]; then
    echo "[HYGIENE FAIL] Forbidden proprietary file tracked in git index:" >&2
    echo "$tracked_bad" >&2
    exit 1
  fi

  history_bad="$(git -C "$ROOT_DIR" log --all --name-only --pretty=format: | grep -iE "$FORBIDDEN_EXT_REGEX" || true)"
  if [[ -n "$history_bad" ]]; then
    echo "[HYGIENE FAIL] Forbidden proprietary file found in git history:" >&2
    echo "$history_bad" >&2
    exit 1
  fi

  history_path_leak="$(git -C "$ROOT_DIR" log --all -G"$FORBIDDEN_CONTENT_REGEX" --oneline || true)"
  if [[ -n "$history_path_leak" ]]; then
    echo "[HYGIENE FAIL] Forbidden path marker found in git commit diffs:" >&2
    echo "$history_path_leak" >&2
    exit 1
  fi
fi

echo "[HYGIENE OK] Zero proprietary assets or local system paths in repository, git history, or web/dist."
