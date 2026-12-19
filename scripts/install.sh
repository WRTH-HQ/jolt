#!/bin/sh
set -eu

REPO="rink3y/jolt"
INSTALL_DIR="${JOLT_INSTALL:-${JOLT_HOME:-$HOME/.jolt}}"
VERSION="${JOLT_VERSION:-}"
DRY_RUN=0
NO_MODIFY_PATH="${JOLT_NO_MODIFY_PATH:-0}"

usage() {
  cat <<'EOF'
Install Jolt (compiler, bundled LLVM, core runtime, and standard library).

Usage:
  curl -fsSL https://raw.githubusercontent.com/rink3y/jolt/main/scripts/install.sh | bash
  install.sh [--version <tag>] [--dir <path>] [--no-modify-path] [--dry-run] [--help]

Options:
  --version <tag>   Install a specific release tag (e.g. v0.8.1); defaults to latest
  --dir <path>      Installation prefix (default: $JOLT_INSTALL, $JOLT_HOME, or ~/.jolt)
  --no-modify-path  Do not edit shell profile files to add Jolt to PATH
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
    --no-modify-path)
      NO_MODIFY_PATH=1
      shift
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
    Darwin)
      os_part="macos"
      if [ "$arch" = "x86_64" ] && [ "$(sysctl -n sysctl.proc_translated 2>/dev/null || echo 0)" = "1" ]; then
        arch="arm64"
      fi
      ;;
    MINGW*|MSYS*|CYGWIN*)
      echo "error: on Windows, use PowerShell:" >&2
      echo "  powershell -c \"irm https://raw.githubusercontent.com/${REPO}/main/scripts/install.ps1 | iex\"" >&2
      exit 1
      ;;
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

append_line_if_missing() {
  file="$1"
  line="$2"
  if [ -f "$file" ] && grep -Fq "$line" "$file" 2>/dev/null; then
    return 0
  fi
  mkdir -p "$(dirname "$file")"
  {
    echo ""
    echo "# Jolt"
    echo "$line"
  } >> "$file"
}

configure_shell_path() {
  bin_dir="${INSTALL_DIR}/bin"
  case ":${PATH}:" in
    *":${bin_dir}:"*) return 0 ;;
  esac
  if [ "$NO_MODIFY_PATH" = "1" ]; then
    echo ""
    echo "Add Jolt to your PATH:"
    echo "  export PATH=\"${bin_dir}:\$PATH\""
    return 0
  fi

  shell_name="$(basename "${SHELL:-sh}")"
  export_line="export PATH=\"${bin_dir}:\$PATH\""
  profile=""
  case "$shell_name" in
    zsh)
      profile="${ZDOTDIR:-$HOME}/.zshrc"
      append_line_if_missing "$profile" "$export_line"
      ;;
    bash)
      if [ -f "$HOME/.bashrc" ]; then
        profile="$HOME/.bashrc"
      else
        profile="$HOME/.bash_profile"
      fi
      append_line_if_missing "$profile" "$export_line"
      ;;
    fish)
      profile="${XDG_CONFIG_HOME:-$HOME/.config}/fish/config.fish"
      append_line_if_missing "$profile" "fish_add_path \"${bin_dir}\""
      ;;
    *)
      profile="$HOME/.profile"
      append_line_if_missing "$profile" "$export_line"
      ;;
  esac

  echo ""
  echo "Added ${bin_dir} to PATH in ${profile}"
  echo "To get started, restart your shell or run:"
  echo "  source ${profile}"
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

INSTALLED_VER="$("${INSTALL_DIR}/bin/jolt" --version 2>/dev/null || echo "jolt ${VERSION}")"
echo "Installed ${INSTALLED_VER} to ${INSTALL_DIR}"
configure_shell_path
echo ""
echo "Run 'jolt --help' to get started."
