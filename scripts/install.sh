#!/bin/sh
# Standalone installer for Pickforge Talanton (Linux and macOS).
# Installs `talanton` and the `pickcheck` compatibility alias into a
# user-writable directory without Node.js or sudo.
#
#   curl -fsSL https://pickforge.dev/talanton/install.sh | sh
set -eu

DEFAULT_RELEASE_BASE_URL="https://github.com/pickforge/pickcheck/releases"
DEFAULT_PUBLIC_KEY="RWRnkKBrTv0B72xZ3csjZm6Lay5p+GIJInAMGP5zE4U51qZ6e2yJBEfT"

die() {
  printf 'talanton install: %s\n' "$1" >&2
  exit 1
}

usage() {
  cat <<'EOF'
Usage: install.sh [options]

Options:
  --version <X.Y.Z>           Install a specific release version (default: latest)
  --bin-dir <dir>             Destination directory (default: $HOME/.local/bin)
  --release-base-url <url>    Override GitHub releases base URL
  --public-key <key>          Override minisign Ed25519 public key
  --require-signature         Fail if minisign is not installed
  -h, --help                  Show this help
EOF
}

detect_os() {
  os_raw=$(uname -s 2>/dev/null || true)
  case "$os_raw" in
    Linux) printf 'linux' ;;
    Darwin) printf 'darwin' ;;
    *) die "unsupported operating system: ${os_raw:-unknown}" ;;
  esac
}

detect_arch() {
  arch_raw=$(uname -m 2>/dev/null || true)
  case "$arch_raw" in
    x86_64|amd64) printf 'x86_64' ;;
    aarch64|arm64) printf 'aarch64' ;;
    *) die "unsupported CPU architecture: ${arch_raw:-unknown}" ;;
  esac
}

detect_target() {
  os=$(detect_os)
  arch=$(detect_arch)
  case "${os}:${arch}" in
    linux:x86_64) printf 'x86_64-unknown-linux-gnu' ;;
    linux:aarch64) printf 'aarch64-unknown-linux-gnu' ;;
    darwin:aarch64) printf 'aarch64-apple-darwin' ;;
    darwin:x86_64) printf 'x86_64-apple-darwin' ;;
    *) die "no release build for ${os}/${arch}" ;;
  esac
}

fetch_url() {
  url=$1
  dest=$2
  case "$url" in
    file://*)
      src=${url#file://}
      [ -f "$src" ] || die "release file not found: $src"
      cp "$src" "$dest"
      ;;
    https://*)
      command -v curl >/dev/null 2>&1 || die "curl is required to download releases"
      curl -q --proto '=https' --proto-redir '=https' --tlsv1.2 \
        --fail --location --max-redirs 5 --silent --show-error \
        --connect-timeout 15 --max-time 300 \
        --output "$dest" --url "$url" \
        || die "failed to download $url"
      ;;
    *)
      die "refusing non-HTTPS release URL: $url"
      ;;
  esac
}

json_top_string() {
  tr -d '\r\n' < "$1" | awk -v k="$2" '
    {
      if (match($0, "\"" k "\"[[:space:]]*:[[:space:]]*\"[^\"]+\"")) {
        s = substr($0, RSTART, RLENGTH)
        sub(/^[^:]*:[[:space:]]*"/, "", s)
        sub(/"$/, "", s)
        print s
      }
    }
  '
}

json_top_uint() {
  tr -d '\r\n' < "$1" | awk -v k="$2" '
    {
      if (match($0, "\"" k "\"[[:space:]]*:[[:space:]]*[0-9]+")) {
        s = substr($0, RSTART, RLENGTH)
        sub(/^[^:]*:[[:space:]]*/, "", s)
        print s
      }
    }
  '
}

json_asset_fields() {
  tr -d '\r\n' < "$1" | awk -v name="$2" '
    {
      pos = index($0, "\"" name "\"")
      if (pos == 0) exit 1
      rest = substr($0, pos + length(name) + 2)
      b1 = index(rest, "{")
      b2 = index(rest, "}")
      if (b1 == 0 || b2 <= b1) exit 1
      block = substr(rest, b1, b2 - b1 + 1)
      size = ""
      sha = ""
      if (match(block, /"size"[[:space:]]*:[[:space:]]*[0-9]+/)) {
        size = substr(block, RSTART, RLENGTH)
        sub(/^[^:]*:[[:space:]]*/, "", size)
      }
      if (match(block, /"sha256"[[:space:]]*:[[:space:]]*"[0-9A-Fa-f]+"/)) {
        sha = substr(block, RSTART, RLENGTH)
        sub(/^[^:]*:[[:space:]]*"/, "", sha)
        sub(/"$/, "", sha)
      }
      if (size == "" || sha == "") exit 1
      print size " " tolower(sha)
    }
  '
}

verify_expiry() {
  expires=$1
  [ -n "$expires" ] || die "the release update manifest has no expiry"
  now=$(date -u +%s)
  if [ "$now" -gt "$expires" ]; then
    die "the release update manifest has expired"
  fi
}

verify_signature() {
  manifest_path=$1
  sig_path=$2
  pub_key=$3
  require_sig=$4
  if command -v minisign >/dev/null 2>&1; then
    minisign -V -P "$pub_key" -m "$manifest_path" -x "$sig_path" >/dev/null 2>&1 \
      || die "update.json signature verification failed"
    return 0
  fi
  if [ "$require_sig" = "1" ]; then
    die "minisign is required (--require-signature) but not found in PATH"
  fi
  printf 'note: minisign not found; verified HTTPS manifest and SHA-256 (talanton update verifies Ed25519 natively)\n' >&2
}

sha256_file() {
  if command -v sha256sum >/dev/null 2>&1; then
    sha256sum "$1" | awk '{ print tolower($1) }'
    return 0
  fi
  if command -v shasum >/dev/null 2>&1; then
    shasum -a 256 "$1" | awk '{ print tolower($1) }'
    return 0
  fi
  die "sha256sum or shasum is required to verify the download"
}

verify_archive() {
  archive_path=$1
  expected_size=$2
  expected_sha=$3
  actual_size=$(wc -c < "$archive_path" | tr -d ' ')
  [ "$actual_size" = "$expected_size" ] \
    || die "download size mismatch (expected $expected_size, got $actual_size)"
  actual_sha=$(sha256_file "$archive_path")
  [ "$actual_sha" = "$expected_sha" ] \
    || die "download SHA-256 mismatch (expected $expected_sha, got $actual_sha)"
}

find_binary() {
  unpack_dir=$1
  target=$2
  name=$3
  for candidate in \
    "$unpack_dir/pickforge-talanton-$target/$name" \
    "$unpack_dir/$name" \
    "$unpack_dir/pickcheck-$target/$name"; do
    if [ -f "$candidate" ]; then
      printf '%s' "$candidate"
      return 0
    fi
  done
  return 1
}

verify_binary_runs() {
  bin_path=$1
  expected_version=$2
  chmod 0755 "$bin_path"
  printed=$("$bin_path" --version 2>/dev/null || true)
  case "$printed" in
    "talanton $expected_version"|"pickcheck $expected_version") return 0 ;;
    *) die "downloaded binary failed --version check (got: ${printed:-empty})" ;;
  esac
}

install_atomic() {
  src=$1
  dest=$2
  dest_dir=$(dirname "$dest")
  mkdir -p "$dest_dir"
  staged="$dest_dir/.$(basename "$dest").install.$$"
  cp "$src" "$staged"
  chmod 0755 "$staged"
  if [ -f "$dest" ] && [ ! -L "$dest" ]; then
    cp "$dest" "$dest.prev" 2>/dev/null || true
    chmod 0755 "$dest.prev" 2>/dev/null || true
  fi
  mv "$staged" "$dest"
}

print_path_hint() {
  dir=$1
  case ":${PATH:-}:" in
    *":$dir:"*) return 0 ;;
  esac
  printf '\nAdd %s to your PATH:\n  export PATH="%s:$PATH"\n' "$dir" "$dir"
}

resolve_asset() {
  manifest_path=$1
  target=$2
  primary="pickforge-talanton-${target}.tar.xz"
  if fields=$(json_asset_fields "$manifest_path" "$primary" 2>/dev/null); then
    printf '%s %s' "$primary" "$fields"
    return 0
  fi
  legacy="pickcheck-${target}.tar.xz"
  if fields=$(json_asset_fields "$manifest_path" "$legacy" 2>/dev/null); then
    printf '%s %s' "$legacy" "$fields"
    return 0
  fi
  die "release manifest has no archive for $target"
}

install_from_archive() {
  unpack_dir=$1
  target=$2
  version=$3
  bin_dir=$4
  talanton_bin=$(find_binary "$unpack_dir" "$target" "talanton" || true)
  pickcheck_bin=$(find_binary "$unpack_dir" "$target" "pickcheck" || true)
  if [ -n "$talanton_bin" ]; then
    verify_binary_runs "$talanton_bin" "$version"
    install_atomic "$talanton_bin" "$bin_dir/talanton"
  elif [ -n "$pickcheck_bin" ]; then
    verify_binary_runs "$pickcheck_bin" "$version"
    install_atomic "$pickcheck_bin" "$bin_dir/talanton"
  else
    die "archive does not contain a talanton binary"
  fi
  if [ -n "$pickcheck_bin" ]; then
    verify_binary_runs "$pickcheck_bin" "$version"
    install_atomic "$pickcheck_bin" "$bin_dir/pickcheck"
  else
    ln -sf "talanton" "$bin_dir/pickcheck"
  fi
}

main() {
  req_version=${TALANTON_VERSION:-}
  bin_dir=${TALANTON_BIN_DIR:-${PICKCHECK_BIN_DIR:-$HOME/.local/bin}}
  base_url=${TALANTON_RELEASE_BASE_URL:-$DEFAULT_RELEASE_BASE_URL}
  pub_key=${TALANTON_PUBLIC_KEY:-$DEFAULT_PUBLIC_KEY}
  require_sig=${TALANTON_REQUIRE_SIGNATURE:-0}

  while [ $# -gt 0 ]; do
    case "$1" in
      --version) shift; req_version=${1:-}; [ -n "$req_version" ] || die "--version needs a value" ;;
      --bin-dir) shift; bin_dir=${1:-}; [ -n "$bin_dir" ] || die "--bin-dir needs a value" ;;
      --release-base-url) shift; base_url=${1:-}; [ -n "$base_url" ] || die "--release-base-url needs a value" ;;
      --public-key) shift; pub_key=${1:-}; [ -n "$pub_key" ] || die "--public-key needs a value" ;;
      --require-signature) require_sig=1 ;;
      -h|--help) usage; exit 0 ;;
      *) die "unknown option: $1" ;;
    esac
    shift
  done

  target=$(detect_target)
  work=$(mktemp -d)
  trap 'rm -rf "$work"' EXIT HUP INT TERM

  base_url=${base_url%/}
  if [ -n "$req_version" ]; then
    clean_ver=${req_version#v}
    manifest_url="$base_url/download/v$clean_ver/update.json"
  else
    manifest_url="$base_url/latest/download/update.json"
  fi

  fetch_url "$manifest_url" "$work/update.json"
  version=$(json_top_string "$work/update.json" "version")
  [ -n "$version" ] || die "cannot read version from update.json"
  if [ -n "$req_version" ]; then
    [ "$version" = "$clean_ver" ] \
      || die "manifest version '$version' does not match requested '$clean_ver'"
  else
    expires=$(json_top_uint "$work/update.json" "expires")
    verify_expiry "$expires"
  fi

  fetch_url "$base_url/download/v$version/update.json.minisig" "$work/update.json.minisig"
  verify_signature "$work/update.json" "$work/update.json.minisig" "$pub_key" "$require_sig"

  asset_info=$(resolve_asset "$work/update.json" "$target")
  IFS=' ' read -r archive_name expected_size expected_sha <<EOF
$asset_info
EOF

  fetch_url "$base_url/download/v$version/$archive_name" "$work/$archive_name"
  verify_archive "$work/$archive_name" "$expected_size" "$expected_sha"

  mkdir -p "$work/unpacked"
  tar --no-same-owner -xJf "$work/$archive_name" -C "$work/unpacked" \
    || die "failed to unpack $archive_name (tar + xz required)"

  install_from_archive "$work/unpacked" "$target" "$version" "$bin_dir"
  printf 'installed talanton %s to %s/talanton (compatibility alias: %s/pickcheck)\n' \
    "$version" "$bin_dir" "$bin_dir"
  print_path_hint "$bin_dir"
}

main "$@"
