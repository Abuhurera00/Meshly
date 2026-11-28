#!/bin/sh
# Meshly installer for macOS and Linux.
#   curl -fsSL https://github.com/Abuhurera00/meshly/releases/latest/download/install.sh | sh
# Options (environment):
#   MESHLY_VERSION   release tag to install (default: latest)
#   MESHLY_INSTALL   install directory (default: ~/.meshly/bin)
#   MESHLY_ARCHIVE   install from a local archive instead of downloading
set -eu

REPO="Abuhurera00/meshly"
DEST="${MESHLY_INSTALL:-$HOME/.meshly/bin}"

say() { printf '%s\n' "$*"; }
fail() { printf 'meshly install: %s\n' "$*" >&2; exit 1; }

os=$(uname -s)
arch=$(uname -m)
case "$os" in
  Linux) os_part="unknown-linux-gnu" ;;
  Darwin) os_part="apple-darwin" ;;
  *) fail "unsupported OS: $os (use install.ps1 on Windows)" ;;
esac
case "$arch" in
  x86_64 | amd64) arch_part="x86_64" ;;
  arm64 | aarch64) arch_part="aarch64" ;;
  *) fail "unsupported CPU: $arch" ;;
esac
target="${arch_part}-${os_part}"
asset="meshly-${target}.tar.gz"

if [ -n "${MESHLY_VERSION:-}" ]; then
  base="https://github.com/${REPO}/releases/download/${MESHLY_VERSION}"
else
  base="https://github.com/${REPO}/releases/latest/download"
fi

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT INT TERM

fetch() {
  if command -v curl >/dev/null 2>&1; then curl -fsSL "$1" -o "$2"
  elif command -v wget >/dev/null 2>&1; then wget -qO "$2" "$1"
  else fail "need curl or wget"; fi
}

sha256() {
  if command -v sha256sum >/dev/null 2>&1; then sha256sum "$1" | awk '{print $1}'
  else shasum -a 256 "$1" | awk '{print $1}'; fi
}

if [ -n "${MESHLY_ARCHIVE:-}" ]; then
  cp "$MESHLY_ARCHIVE" "$tmp/$asset"
else
  say "Downloading ${asset}..."
  fetch "${base}/${asset}" "$tmp/$asset" || fail "download failed: ${base}/${asset}"
  fetch "${base}/SHA256SUMS" "$tmp/SHA256SUMS" || fail "could not download checksums"
  expected=$(grep " ${asset}\$" "$tmp/SHA256SUMS" | awk '{print $1}')
  [ -n "$expected" ] || fail "no checksum for ${asset}"
  actual=$(sha256 "$tmp/$asset")
  [ "$expected" = "$actual" ] || fail "checksum mismatch for ${asset}"
  say "Checksum OK."
fi

tar -xzf "$tmp/$asset" -C "$tmp"
mkdir -p "$DEST"
cp "$tmp/meshly" "$DEST/meshly"
chmod 0755 "$DEST/meshly"

say ""
say "Meshly installed to $DEST/meshly"
case ":$PATH:" in
  *":$DEST:"*) ;;
  *) say "Add it to your PATH:  export PATH=\"$DEST:\$PATH\"" ;;
esac
say ""
say "Next:  meshly pair                    # pair a screen"
say "       meshly demo                    # see it work"
say "       meshly integrate claude-code   # connect your agent"
