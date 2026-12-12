#!/usr/bin/env bash
# Runs Pickforge Talanton in SARIF mode for the composite GitHub Action.
# Exits 0 on exit codes 0 and 1 (recording the exit code in GITHUB_OUTPUT so
# SARIF upload runs before the gate fails), and exits immediately on errors (2+).
set -euo pipefail

bin="${TALANTON_BIN:-${PICKCHECK_BIN:-}}"
if [ -z "$bin" ] || [ ! -x "$bin" ]; then
  echo "error: TALANTON_BIN must point to an executable talanton binary" >&2
  exit 2
fi

upload_sarif="${INPUT_UPLOAD_SARIF:-true}"
if [ "$upload_sarif" != "true" ] && [ "$upload_sarif" != "false" ]; then
  echo "error: upload-sarif must be 'true' or 'false' (got '$upload_sarif')" >&2
  exit 2
fi

base="${INPUT_BASE:-}"
if [ -z "$base" ]; then
  echo "error: base ref is empty" >&2
  exit 2
fi

sarif_file="${INPUT_SARIF_FILE:-talanton.sarif}"
if [ -z "$sarif_file" ] || [[ "$sarif_file" == *$'\n'* ]] || [[ "$sarif_file" == *$'\r'* ]]; then
  echo "error: sarif-file must be a single-line non-empty path" >&2
  exit 2
fi

args=(check "--base=${base}" --format sarif)
if [ -n "${INPUT_FAIL_ON:-}" ]; then
  args+=("--fail-on=${INPUT_FAIL_ON}")
fi
if [ -n "${INPUT_CONFIG:-}" ]; then
  args+=("--config=${INPUT_CONFIG}")
fi

extra_paths=()
if [ -n "${INPUT_PATHS:-}" ]; then
  while IFS= read -r line || [ -n "$line" ]; do
    line="${line%$'\r'}"
    if [ -n "$line" ]; then
      extra_paths+=("$line")
    fi
  done <<< "$INPUT_PATHS"
fi
if [ "${#extra_paths[@]}" -gt 0 ]; then
  args+=(-- "${extra_paths[@]}")
fi

sarif_dir="$(dirname "$sarif_file")"
mkdir -p "$sarif_dir"
tmp_sarif="$(mktemp "${sarif_dir%/}/.talanton-sarif.XXXXXX")"
cleanup() {
  rm -f "$tmp_sarif"
}
trap cleanup EXIT

rc=0
TALANTON_NO_UPDATE_CHECK=1 PICKCHECK_NO_UPDATE_CHECK=1 "$bin" "${args[@]}" > "$tmp_sarif" || rc=$?

if [ "$rc" -eq 0 ] || [ "$rc" -eq 1 ]; then
  if [ ! -s "$tmp_sarif" ]; then
    echo "error: talanton produced an empty SARIF output" >&2
    exit 2
  fi
  mv "$tmp_sarif" "$sarif_file"
  if [ -n "${GITHUB_OUTPUT:-}" ]; then
    {
      printf 'exit-code=%s\n' "$rc"
      printf 'has-sarif=true\n'
    } >> "$GITHUB_OUTPUT"
  fi
  exit 0
fi

if [ -n "${GITHUB_OUTPUT:-}" ]; then
  {
    printf 'exit-code=%s\n' "$rc"
    printf 'has-sarif=false\n'
  } >> "$GITHUB_OUTPUT"
fi
exit "$rc"
