#!/usr/bin/env bash
# =============================================================================
# gitpm (Git Profile Manager) - Linux Installer
#
# Downloads the pre-built release binary from GitHub Releases and installs
# the `gitpm` command on your Linux system.
#
# Usage:
#   ./setup.sh                # Install latest release to /usr/local/bin
#   ./setup.sh --user         # Install latest release to ~/.local/bin (no sudo)
#   ./setup.sh v0.1.0         # Install a specific release tag
#
# One-line remote install:
#   curl -fsSL https://raw.githubusercontent.com/RashmithaDeSilva/Git_Profile_Manager/main/setup.sh | bash
# =============================================================================

set -euo pipefail

REPO="RashmithaDeSilva/Git_Profile_Manager"
BIN_NAME="gitpm"
INSTALL_USER_LOCAL=false
VERSION=""

# Parse optional CLI arguments
for arg in "$@"; do
  case "$arg" in
    --user)
      INSTALL_USER_LOCAL=true
      ;;
    -h|--help)
      echo "Usage: $0 [--user] [version-tag]"
      echo "  --user         Install into ~/.local/bin instead of /usr/local/bin"
      echo "  version-tag    Optional GitHub release tag (e.g. v0.1.0). Defaults to latest."
      exit 0
      ;;
    *)
      VERSION="$arg"
      ;;
  esac
done

# 1. Verify we are running on Linux
OS="$(uname -s)"
if [ "$OS" != "Linux" ]; then
  echo "Error: This installer currently supports Linux only (detected: $OS)." >&2
  exit 1
fi

# 2. Detect CPU architecture to pick the matching release asset
ARCH="$(uname -m)"
case "$ARCH" in
  x86_64|amd64)
    ASSET_NAME="gitpm-linux-x86_64"
    ;;
  aarch64|arm64)
    ASSET_NAME="gitpm-linux-aarch64"
    ;;
  *)
    echo "Error: Unsupported Linux architecture '$ARCH'. Supported: x86_64, aarch64." >&2
    exit 1
    ;;
esac

# 3. Build GitHub Releases download URLs
if [ -n "$VERSION" ]; then
  BASE_URL="https://github.com/${REPO}/releases/download/${VERSION}"
else
  BASE_URL="https://github.com/${REPO}/releases/latest/download"
fi

BIN_URL="${BASE_URL}/${ASSET_NAME}"
CHECKSUMS_URL="${BASE_URL}/checksums.txt"

# Helper function to download a URL using curl or wget
download_file() {
  local url="$1"
  local dest="$2"
  if command -v curl >/dev/null 2>&1; then
    curl -fsSL "$url" -o "$dest"
  elif command -v wget >/dev/null 2>&1; then
    wget -qO "$dest" "$url"
  else
    echo "Error: Neither 'curl' nor 'wget' is installed. Please install one and retry." >&2
    exit 1
  fi
}

# 4. Download the compiled binary into a clean temporary directory
TMP_DIR="$(mktemp -d)"
trap 'rm -rf "$TMP_DIR"' EXIT

echo "Downloading ${BIN_NAME} (${ASSET_NAME}) from GitHub Releases..."
if ! download_file "$BIN_URL" "${TMP_DIR}/${ASSET_NAME}"; then
  echo "Error: Failed to download ${BIN_URL}" >&2
  echo "Make sure a GitHub Release exists at https://github.com/${REPO}/releases" >&2
  exit 1
fi

# 5. Verify SHA-256 checksum when sha256sum and checksums.txt are available
if command -v sha256sum >/dev/null 2>&1; then
  if download_file "$CHECKSUMS_URL" "${TMP_DIR}/checksums.txt" 2>/dev/null; then
    EXPECTED_HASH="$(grep " ${ASSET_NAME}$" "${TMP_DIR}/checksums.txt" | awk '{print $1}' || true)"
    if [ -n "$EXPECTED_HASH" ]; then
      ACTUAL_HASH="$(sha256sum "${TMP_DIR}/${ASSET_NAME}" | awk '{print $1}')"
      if [ "$EXPECTED_HASH" != "$ACTUAL_HASH" ]; then
        echo "Error: Checksum verification failed!" >&2
        echo "  Expected: $EXPECTED_HASH" >&2
        echo "  Actual:   $ACTUAL_HASH" >&2
        exit 1
      fi
      echo "Checksum verified."
    fi
  fi
fi

chmod +x "${TMP_DIR}/${ASSET_NAME}"

# 6. Choose install directory (/usr/local/bin by default, or ~/.local/bin with --user)
if [ "$INSTALL_USER_LOCAL" = true ]; then
  INSTALL_DIR="${HOME}/.local/bin"
elif [ "$(id -u)" -eq 0 ] || [ -w "/usr/local/bin" ]; then
  INSTALL_DIR="/usr/local/bin"
elif command -v sudo >/dev/null 2>&1; then
  INSTALL_DIR="/usr/local/bin"
else
  INSTALL_DIR="${HOME}/.local/bin"
fi

echo "Installing ${BIN_NAME} to ${INSTALL_DIR}/${BIN_NAME}..."
if [ "$INSTALL_DIR" = "/usr/local/bin" ] && [ ! -w "$INSTALL_DIR" ]; then
  sudo mkdir -p "$INSTALL_DIR"
  sudo install -m 755 "${TMP_DIR}/${ASSET_NAME}" "${INSTALL_DIR}/${BIN_NAME}"
else
  mkdir -p "$INSTALL_DIR"
  install -m 755 "${TMP_DIR}/${ASSET_NAME}" "${INSTALL_DIR}/${BIN_NAME}"
fi

# 7. Confirm installation
echo ""
echo "Successfully installed ${BIN_NAME}!"
if command -v "$BIN_NAME" >/dev/null 2>&1; then
  "${BIN_NAME}" --version
  echo "Run 'gitpm help' to get started."
else
  echo "Note: '${INSTALL_DIR}' is not in your PATH yet."
  echo "Add this line to your ~/.bashrc or ~/.zshrc:"
  echo "  export PATH=\"${INSTALL_DIR}:\$PATH\""
fi
