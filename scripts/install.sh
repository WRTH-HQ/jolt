#!/bin/sh
set -eu

REPO="rink3y/jolt"
INSTALL_DIR="${JOLT_HOME:-$HOME/.jolt}"
VERSION=""
DRY_RUN=0

usage() {
  cat <<'EOF'
Install the Jolt compiler, core runtime, and standard library.

Usage:
  install.sh [--version <tag>] [--dir <path>] [--dry-run] [--help]

Options:
  --version <tag>   Install a specific release tag (e.g. v0.7.6); defaults to latest
  --dir <path>      Installation prefix (default: $JOLT_HOME or ~/.jolt)
  --dry-run         Print resolved platform and download URL without installing
  --help            Show this message
EOF
}

while [ "$#" -gt 0 ]; do
  case "$1" in
    --version)
      [ "$#" -ge 2 ] || { echo "error: --version requires a tag" >&2; exit 2; }
      VERSION="$2"
      shift 2
      ;;
    --dir)
      [ "$#" -ge 2 ] || { echo "error: --dir requires a path" >&2; exit 2; }
      INSTALL_DIR="$2"
      shift 2
      ;;
    --dry-run)
      DRY_RUN=1
      shift
      ;;
    -h|--help)
      usage
      exit 0
      ;;
    *)
      echo "error: unknown option: $1" >&2
      usage >&2
      exit 2
      ;;
  esac
done

detect_target() {
  os="$(uname -s)"
  arch="$(uname -m)"
  case "$os" in
    Linux)  os_part="linux" ;;
    Darwin) os_part="macos" ;;
    *)
      echo "error: unsupported OS '$os' (supported: Linux, macOS)" >&2
      exit 1
      ;;
  esac
  case "$arch" in
    x86_64|amd64)   arch_part="x86_64" ;;
    arm64|aarch64)  arch_part="arm64" ;;
    *)
      echo "error: unsupported architecture '$arch' (supported: x86_64, arm64)" >&2
      exit 1
      ;;
  esac
  printf '%s-%s' "$os_part" "$arch_part"
}

resolve_latest_tag() {
  api="https://api.github.com/repos/${REPO}/releases/latest"
  tag="$(curl -fsSL "$api" | sed -n 's/.*"tag_name"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' | head -n 1)"
  if [ -z "$tag" ]; then
    echo "error: failed to resolve latest Jolt release tag from GitHub" >&2
    exit 1
  fi
  printf '%s' "$tag"
}

verify_sha256() {
  archive="$1"
  sums="$2"
  name="$(basename "$archive")"
  expected="$(awk -v f="$name" '$2 == f || $2 == ("*" f) { print $1; exit }' "$sums")"
  if [ -z "$expected" ]; then
    echo "error: checksum entry for $name not found in SHA256SUMS" >&2
    exit 1
  fi
  if command -v sha256sum >/dev/null 2>&1; then
    actual="$(sha256sum "$archive" | awk '{ print $1 }')"
  elif command -v shasum >/dev/null 2>&1; then
    actual="$(shasum -a 256 "$archive" | awk '{ print $1 }')"
  else
    echo "warning: neither sha256sum nor shasum found; skipping checksum verification" >&2
    return 0
  fi
  if [ "$actual" != "$expected" ]; then
    echo "error: checksum mismatch for $name (expected $expected, got $actual)" >&2
    exit 1
  fi
}

TARGET="$(detect_target)"
if [ -z "$VERSION" ]; then
  if [ "$DRY_RUN" -eq 1 ]; then
    VERSION="latest"
  else
    VERSION="$(resolve_latest_tag)"
  fi
fi

ARCHIVE="jolt-${VERSION}-${TARGET}.tar.gz"
BASE_URL="https://github.com/${REPO}/releases/download/${VERSION}"
ARCHIVE_URL="${BASE_URL}/${ARCHIVE}"
SUMS_URL="${BASE_URL}/SHA256SUMS"

if [ "$DRY_RUN" -eq 1 ]; then
  echo "target:      ${TARGET}"
  echo "version:     ${VERSION}"
  echo "install dir: ${INSTALL_DIR}"
  echo "archive url: ${ARCHIVE_URL}"
  exit 0
fi

command -v curl >/dev/null 2>&1 || { echo "error: curl is required" >&2; exit 1; }
command -v tar >/dev/null 2>&1 || { echo "error: tar is required" >&2; exit 1; }

TMP_DIR="$(mktemp -d)"
trap 'rm -rf "$TMP_DIR"' EXIT

echo "Downloading Jolt ${VERSION} (${TARGET})..."
curl -fsSL "$ARCHIVE_URL" -o "${TMP_DIR}/${ARCHIVE}"
if curl -fsSL "$SUMS_URL" -o "${TMP_DIR}/SHA256SUMS" 2>/dev/null; then
  verify_sha256 "${TMP_DIR}/${ARCHIVE}" "${TMP_DIR}/SHA256SUMS"
fi

rm -rf "${INSTALL_DIR}/lib/std"
mkdir -p "${INSTALL_DIR}"
tar -xzf "${TMP_DIR}/${ARCHIVE}" -C "${INSTALL_DIR}"
chmod +x "${INSTALL_DIR}/bin/jolt"

echo "Installed Jolt ${VERSION} to ${INSTALL_DIR}"
case ":${PATH}:" in
  *":${INSTALL_DIR}/bin:"*) ;;
  *)
    echo ""
    echo "Add Jolt to your PATH:"
    echo "  export PATH=\"${INSTALL_DIR}/bin:\$PATH\""
    ;;
esac
