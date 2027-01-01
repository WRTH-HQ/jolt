#!/bin/sh
set -eu

REPO="WRTH-HQ/jolt"
INSTALL_DIR="${JOLT_INSTALL:-${JOLT_HOME:-$HOME/.jolt}}"
VERSION="${JOLT_VERSION:-}"
DRY_RUN=0
NO_MODIFY_PATH="${JOLT_NO_MODIFY_PATH:-0}"

if [ -t 1 ] && [ -z "${NO_COLOR:-}" ] && [ "${TERM:-}" != "dumb" ]; then
  C_RESET="$(printf '\033[0m')"
  C_BOLD="$(printf '\033[1m')"
  C_DIM="$(printf '\033[2m')"
  C_YELLOW="$(printf '\033[1;33m')"
  C_GREEN="$(printf '\033[1;32m')"
  C_CYAN="$(printf '\033[36m')"
  C_RED="$(printf '\033[1;31m')"
else
  C_RESET=""
  C_BOLD=""
  C_DIM=""
  C_YELLOW=""
  C_GREEN=""
  C_CYAN=""
  C_RED=""
fi

pretty_path() {
  case "$1" in
    "$HOME"/*) printf '~/%s' "${1#"$HOME"/}" ;;
    "$HOME")   printf '~' ;;
    *)         printf '%s' "$1" ;;
  esac
}

die() {
  printf '%s✗ error:%s %s\n' "$C_RED" "$C_RESET" "$1" >&2
  exit 1
}

step_ok() {
  printf '  %s✓%s %-10s %s%s%s\n' "$C_GREEN" "$C_RESET" "$1" "$C_DIM" "$2" "$C_RESET"
}

usage() {
  cat <<'EOF'
Install Jolt (compiler, bundled LLVM, core runtime, and standard library).

Usage:
  curl -fsSL https://raw.githubusercontent.com/WRTH-HQ/jolt/main/scripts/install.sh | bash
  install.sh [--version <tag>] [--dir <path>] [--no-modify-path] [--dry-run] [--help]

Options:
  --version <tag>   Install a specific release tag (e.g. v0.8.2); defaults to latest
  --dir <path>      Installation prefix (default: $JOLT_INSTALL, $JOLT_HOME, or ~/.jolt)
  --no-modify-path  Do not edit shell profile files to add Jolt to PATH
  --dry-run         Print resolved platform and download URL without installing
  --help            Show this message
EOF
}

while [ "$#" -gt 0 ]; do
  case "$1" in
    --version)
      [ "$#" -ge 2 ] || { printf '%s✗ error:%s --version requires a tag\n' "$C_RED" "$C_RESET" >&2; exit 2; }
      VERSION="$2"
      shift 2
      ;;
    --dir)
      [ "$#" -ge 2 ] || { printf '%s✗ error:%s --dir requires a path\n' "$C_RED" "$C_RESET" >&2; exit 2; }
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
      printf '%s✗ error:%s unknown option: %s\n' "$C_RED" "$C_RESET" "$1" >&2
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
      printf '%s✗ error:%s on Windows, use PowerShell:\n' "$C_RED" "$C_RESET" >&2
      printf '  %spowershell -c "irm https://raw.githubusercontent.com/%s/main/scripts/install.ps1 | iex"%s\n' "$C_CYAN" "$REPO" "$C_RESET" >&2
      exit 1
      ;;
    *)
      die "unsupported OS '$os' (supported: Linux, macOS)"
      ;;
  esac
  case "$arch" in
    x86_64|amd64)   arch_part="x86_64" ;;
    arm64|aarch64)  arch_part="arm64" ;;
    *)
      die "unsupported architecture '$arch' (supported: x86_64, arm64)"
      ;;
  esac
  printf '%s-%s' "$os_part" "$arch_part"
}

resolve_latest_tag() {
  api="https://api.github.com/repos/${REPO}/releases/latest"
  tag="$(curl -fsSL "$api" | sed -n 's/.*"tag_name"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' | head -n 1)"
  if [ -z "$tag" ]; then
    die "failed to resolve latest Jolt release tag from GitHub"
  fi
  printf '%s' "$tag"
}

verify_sha256() {
  archive="$1"
  sums="$2"
  name="$(basename "$archive")"
  expected="$(awk -v f="$name" '$2 == f || $2 == ("*" f) { print $1; exit }' "$sums")"
  if [ -z "$expected" ]; then
    die "checksum entry for $name not found in SHA256SUMS"
  fi
  if command -v sha256sum >/dev/null 2>&1; then
    actual="$(sha256sum "$archive" | awk '{ print $1 }')"
  elif command -v shasum >/dev/null 2>&1; then
    actual="$(shasum -a 256 "$archive" | awk '{ print $1 }')"
  else
    printf '  %s!%s warning    neither sha256sum nor shasum found; skipping checksum verification\n' "$C_YELLOW" "$C_RESET" >&2
    return 0
  fi
  if [ "$actual" != "$expected" ]; then
    die "checksum mismatch for $name (expected $expected, got $actual)"
  fi
  step_ok "verified" "SHA-256 checksum"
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
  pretty_bin="$(pretty_path "$bin_dir")"
  case ":${PATH}:" in
    *":${bin_dir}:"*)
      printf '\n  To get started, run:\n\n    %sjolt --help%s\n' "$C_CYAN" "$C_RESET"
      return 0
      ;;
  esac
  if [ "$NO_MODIFY_PATH" = "1" ]; then
    printf '\n  Add Jolt to your PATH:\n\n    %sexport PATH="%s:$PATH"%s\n' "$C_CYAN" "$bin_dir" "$C_RESET"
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

  pretty_profile="$(pretty_path "$profile")"
  printf '\n  Added %s%s%s to PATH in %s%s%s\n\n' "$C_BOLD" "$pretty_bin" "$C_RESET" "$C_DIM" "$pretty_profile" "$C_RESET"
  printf '  To get started, restart your shell or run:\n\n'
  if [ "$shell_name" = "fish" ]; then
    printf '    %ssource %s%s\n' "$C_CYAN" "$pretty_profile" "$C_RESET"
  else
    printf '    %ssource %s%s\n' "$C_CYAN" "$pretty_profile" "$C_RESET"
  fi
  printf '    %sjolt --help%s\n' "$C_CYAN" "$C_RESET"
}

TARGET="$(detect_target)"
if [ -z "$VERSION" ]; then
  if [ "$DRY_RUN" -eq 1 ]; then
    VERSION="latest"
  else
    VERSION="$(resolve_latest_tag)"
  fi
fi

case "$VERSION" in
  latest|v*) ;;
  *) VERSION="v${VERSION}" ;;
esac

ARCHIVE="jolt-${VERSION}-${TARGET}.tar.gz"
BASE_URL="https://github.com/${REPO}/releases/download/${VERSION}"
ARCHIVE_URL="${BASE_URL}/${ARCHIVE}"
SUMS_URL="${BASE_URL}/SHA256SUMS"

if [ "$DRY_RUN" -eq 1 ]; then
  printf '%s⚡ Jolt%s %s%s  (%s)%s\n' "$C_YELLOW" "$C_RESET" "$C_BOLD" "$VERSION" "$TARGET" "$C_RESET"
  printf '  %sinstall dir%s  %s\n' "$C_DIM" "$C_RESET" "$(pretty_path "$INSTALL_DIR")"
  printf '  %sarchive url%s  %s\n' "$C_DIM" "$C_RESET" "$ARCHIVE_URL"
  exit 0
fi

command -v curl >/dev/null 2>&1 || die "curl is required"
command -v tar >/dev/null 2>&1 || die "tar is required"

TMP_DIR="$(mktemp -d)"
trap 'rm -rf "$TMP_DIR"' EXIT

printf '\n%s⚡ Jolt%s %s%s%s  %s(%s)%s\n\n' "$C_YELLOW" "$C_RESET" "$C_BOLD" "$VERSION" "$C_RESET" "$C_DIM" "$TARGET" "$C_RESET"
printf '  %sdownloading%s  %s\n' "$C_DIM" "$C_RESET" "$ARCHIVE"

if [ -t 2 ] && [ -z "${NO_COLOR:-}" ]; then
  curl --progress-bar -fL "$ARCHIVE_URL" -o "${TMP_DIR}/${ARCHIVE}"
else
  curl -fsSL "$ARCHIVE_URL" -o "${TMP_DIR}/${ARCHIVE}"
fi

if curl -fsSL "$SUMS_URL" -o "${TMP_DIR}/SHA256SUMS" 2>/dev/null; then
  verify_sha256 "${TMP_DIR}/${ARCHIVE}" "${TMP_DIR}/SHA256SUMS"
fi

rm -rf "${INSTALL_DIR}/lib/std"
rm -f "${INSTALL_DIR}/bin/jolt"
mkdir -p "${INSTALL_DIR}"
tar -xzf "${TMP_DIR}/${ARCHIVE}" -C "${INSTALL_DIR}"
chmod +x "${INSTALL_DIR}/bin/jolt"
step_ok "extracted" "$(pretty_path "$INSTALL_DIR")"

INSTALLED_VER="$("${INSTALL_DIR}/bin/jolt" --version 2>/dev/null || echo "jolt ${VERSION}")"
printf '\n%s✓%s %s%s%s was installed successfully!\n' "$C_GREEN" "$C_RESET" "$C_BOLD" "$INSTALLED_VER" "$C_RESET"
configure_shell_path
if command -v code >/dev/null 2>&1; then
  printf '\n  For VS Code support, run:\n\n    %scode --install-extension wrth-hq.jolt%s\n' "$C_CYAN" "$C_RESET"
fi
printf '\n'
