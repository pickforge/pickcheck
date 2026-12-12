#!/usr/bin/env bash
# Installs a pinned, SHA-256-verified Pickforge Talanton release binary for the GitHub Action.
# Supports both `pickforge-talanton-<target>` and legacy `pickcheck-<target>` release archives.
set -euo pipefail

DEFAULT_RELEASE_BASE_URL="https://github.com/pickforge/pickcheck/releases/download"
release_base_url="$DEFAULT_RELEASE_BASE_URL"
custom_base_url=0
os_override=""
arch_override=""
dest_dir=""

while [ "$#" -gt 0 ]; do
  case "$1" in
    --release-base-url)
      release_base_url="${2:?missing value for --release-base-url}"
      custom_base_url=1
      shift 2
      ;;
    --os)
      os_override="${2:?missing value for --os}"
      shift 2
      ;;
    --arch)
      arch_override="${2:?missing value for --arch}"
      shift 2
      ;;
    --dest)
      dest_dir="${2:?missing value for --dest}"
      shift 2
      ;;
    *)
      echo "error: unknown option: $1" >&2
      exit 2
      ;;
  esac
done

version="${TALANTON_VERSION:-${PICKCHECK_VERSION:-}}"
if ! [[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.-]+)?$ ]]; then
  echo "error: version must be a pinned semver without leading 'v' (got '$version')" >&2
  exit 2
fi

pinned_sha256="${TALANTON_SHA256:-${PICKCHECK_SHA256:-}}"
if [ -n "$pinned_sha256" ] && ! [[ "$pinned_sha256" =~ ^[0-9a-fA-F]{64}$ ]]; then
  echo "error: sha256 must be a 64-character hex digest" >&2
  exit 2
fi

detect_os() {
  local raw="${os_override:-${RUNNER_OS:-$(uname -s)}}"
  case "$raw" in
    Linux|linux) echo "Linux" ;;
    macOS|Darwin|darwin) echo "macOS" ;;
    Windows|MINGW*|MSYS*|CYGWIN*) echo "Windows" ;;
    *)
      echo "error: unsupported runner OS '$raw'" >&2
      exit 1
      ;;
  esac
}

detect_arch() {
  local raw="${arch_override:-${RUNNER_ARCH:-$(uname -m)}}"
  case "$raw" in
    X64|x86_64|amd64) echo "X64" ;;
    ARM64|aarch64|arm64) echo "ARM64" ;;
    *)
      echo "error: unsupported runner architecture '$raw'" >&2
      exit 1
      ;;
  esac
}

fetch() {
  local url="$1"
  local out="$2"
  local args=(-fsSL --retry 3 --retry-delay 2 --max-time 120)
  if [ "$custom_base_url" -eq 0 ]; then
    args+=(--proto '=https' --tlsv1.2)
  fi
  curl "${args[@]}" "$url" -o "$out"
}

sha256_of() {
  local file="$1"
  if command -v sha256sum >/dev/null 2>&1; then
    sha256sum "$file" | awk '{print tolower($1)}'
  elif command -v shasum >/dev/null 2>&1; then
    shasum -a 256 "$file" | awk '{print tolower($1)}'
  else
    echo "error: neither sha256sum nor shasum is available" >&2
    exit 1
  fi
}

find_unpacked_bin() {
  local dir="$1"
  local target="$2"
  local ext="$3"
  local candidates=()
  if [ "$ext" = "zip" ]; then
    candidates=(
      "${dir}/talanton.exe"
      "${dir}/pickforge-talanton-${target}/talanton.exe"
      "${dir}/pickcheck.exe"
      "${dir}/pickcheck-${target}/pickcheck.exe"
    )
  else
    candidates=(
      "${dir}/pickforge-talanton-${target}/talanton"
      "${dir}/talanton"
      "${dir}/pickcheck-${target}/pickcheck"
      "${dir}/pickcheck"
    )
  fi
  local path
  for path in "${candidates[@]}"; do
    if [ -f "$path" ] && [ ! -L "$path" ]; then
      printf '%s\n' "$path"
      return 0
    fi
  done
  return 1
}

runner_os="$(detect_os)"
runner_arch="$(detect_arch)"

case "${runner_os}:${runner_arch}" in
  Linux:X64)
    target="x86_64-unknown-linux-gnu"
    ext="tar.xz"
    bin_name="talanton"
    ;;
  Linux:ARM64)
    target="aarch64-unknown-linux-gnu"
    ext="tar.xz"
    bin_name="talanton"
    ;;
  macOS:X64)
    target="x86_64-apple-darwin"
    ext="tar.xz"
    bin_name="talanton"
    ;;
  macOS:ARM64)
    target="aarch64-apple-darwin"
    ext="tar.xz"
    bin_name="talanton"
    ;;
  Windows:X64)
    target="x86_64-pc-windows-msvc"
    ext="zip"
    bin_name="talanton.exe"
    ;;
  *)
    echo "error: no Pickforge Talanton release binary for ${runner_os}/${runner_arch}" >&2
    exit 1
    ;;
esac

release_url="${release_base_url%/}/v${version}"

work_root="${RUNNER_TEMP:-/tmp}"
if command -v cygpath >/dev/null 2>&1; then
  work_root="$(cygpath -u "$work_root")"
fi
mkdir -p "$work_root"
staging="$(mktemp -d "${work_root%/}/talanton-staging.XXXXXX")"
cleanup() {
  rm -rf "$staging"
}
trap cleanup EXIT

archive="pickforge-talanton-${target}.${ext}"
archive_path="${staging}/${archive}"
if ! fetch "${release_url}/${archive}" "$archive_path" 2>/dev/null; then
  archive="pickcheck-${target}.${ext}"
  archive_path="${staging}/${archive}"
  fetch "${release_url}/${archive}" "$archive_path"
fi

if [ -n "$pinned_sha256" ]; then
  expected_sha="$(printf '%s' "$pinned_sha256" | tr '[:upper:]' '[:lower:]')"
else
  checksum_path="${staging}/${archive}.sha256"
  fetch "${release_url}/${archive}.sha256" "$checksum_path"
  checksum_lines="$(tr -d '\r' < "$checksum_path" | sed '/^[[:space:]]*$/d')"
  line_count="$(printf '%s\n' "$checksum_lines" | wc -l | tr -d ' ')"
  if [ "$line_count" -ne 1 ]; then
    echo "error: expected exactly one checksum line in ${archive}.sha256" >&2
    exit 1
  fi
  checksum_re='^([0-9a-fA-F]{64}) [ *](.+)$'
  if ! [[ "$checksum_lines" =~ $checksum_re ]]; then
    echo "error: malformed checksum line in ${archive}.sha256" >&2
    exit 1
  fi
  expected_sha="$(printf '%s' "${BASH_REMATCH[1]}" | tr '[:upper:]' '[:lower:]')"
  listed_name="${BASH_REMATCH[2]}"
  if [ "$listed_name" != "$archive" ]; then
    echo "error: checksum file names '${listed_name}', expected '${archive}'" >&2
    exit 1
  fi
fi

actual_sha="$(sha256_of "$archive_path")"
if [ "$actual_sha" != "$expected_sha" ]; then
  echo "error: SHA-256 mismatch for ${archive} (expected ${expected_sha}, got ${actual_sha})" >&2
  exit 1
fi

unpack_dir="${staging}/unpacked"
mkdir -p "$unpack_dir"
if [ "$ext" = "zip" ]; then
  if command -v unzip >/dev/null 2>&1; then
    unzip -q "$archive_path" -d "$unpack_dir"
  elif [ -x "/c/Windows/System32/tar.exe" ]; then
    "/c/Windows/System32/tar.exe" -xf "$archive_path" -C "$unpack_dir"
  else
    echo "error: cannot unpack ${archive}: unzip is not available" >&2
    exit 1
  fi
else
  tar --no-same-owner -xJf "$archive_path" -C "$unpack_dir"
fi

unpacked_bin="$(find_unpacked_bin "$unpack_dir" "$target" "$ext" || true)"
if [ -z "$unpacked_bin" ]; then
  echo "error: release archive ${archive} does not contain regular file ${bin_name}" >&2
  exit 1
fi

if [ -n "$dest_dir" ]; then
  install_dir="$dest_dir"
  mkdir -p "$install_dir"
else
  install_dir="$(mktemp -d "${work_root%/}/talanton-bin.XXXXXX")"
fi

installed_bin="${install_dir}/${bin_name}"
cp "$unpacked_bin" "$installed_bin"
if [ "$runner_os" != "Windows" ]; then
  chmod 0755 "$installed_bin"
fi

actual_version="$("$installed_bin" --version | tr -d '\r')"
if [ "$actual_version" != "talanton ${version}" ] && [ "$actual_version" != "pickcheck ${version}" ]; then
  echo "error: installed binary reported '${actual_version}', expected 'talanton ${version}'" >&2
  exit 1
fi

if [ -n "${GITHUB_OUTPUT:-}" ]; then
  printf 'binary=%s\n' "$installed_bin" >> "$GITHUB_OUTPUT"
else
  printf '%s\n' "$installed_bin"
fi
