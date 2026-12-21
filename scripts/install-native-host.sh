#!/usr/bin/env bash
# Registers the Velox native messaging host for Chrome/Chromium/Brave/Firefox.
#
# Usage:
#   ./scripts/install-native-host.sh [chrome-extension-id]
set -euo pipefail

HOST_NAME="com.velox.downloadmanager"
EXT_ID="${1:-lmgihhhpbbkhhclpifbknbddjjeagbfg}"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"

EXE="$ROOT/target/release/velox-native-host"
if [[ ! -x "$EXE" ]]; then
  EXE="$ROOT/target/debug/velox-native-host"
fi
if [[ ! -x "$EXE" ]]; then
  echo "velox-native-host bulunamadı. Önce: cargo build -p velox-native-host --release" >&2
  exit 1
fi

write_chrome_manifest() {
  local dir="$1"
  mkdir -p "$dir"
  cat > "$dir/$HOST_NAME.json" <<EOF
{
  "name": "$HOST_NAME",
  "description": "Velox Download Manager native host",
  "path": "$EXE",
  "type": "stdio",
  "allowed_origins": ["chrome-extension://$EXT_ID/"]
}
EOF
}

write_firefox_manifest() {
  local dir="$1"
  mkdir -p "$dir"
  cat > "$dir/$HOST_NAME.json" <<EOF
{
  "name": "$HOST_NAME",
  "description": "Velox Download Manager native host",
  "path": "$EXE",
  "type": "stdio",
  "allowed_extensions": ["velox@velox.local"]
}
EOF
}

if [[ "$(uname -s)" == "Darwin" ]]; then
  write_chrome_manifest "$HOME/Library/Application Support/Google/Chrome/NativeMessagingHosts"
  write_chrome_manifest "$HOME/Library/Application Support/Chromium/NativeMessagingHosts"
  write_chrome_manifest "$HOME/Library/Application Support/BraveSoftware/Brave-Browser/NativeMessagingHosts"
  write_firefox_manifest "$HOME/Library/Application Support/Mozilla/NativeMessagingHosts"
else
  write_chrome_manifest "$HOME/.config/google-chrome/NativeMessagingHosts"
  write_chrome_manifest "$HOME/.config/chromium/NativeMessagingHosts"
  write_chrome_manifest "$HOME/.config/BraveSoftware/Brave-Browser/NativeMessagingHosts"
  write_firefox_manifest "$HOME/.mozilla/native-messaging-hosts"
fi

echo "Native host kaydedildi: $EXE (Chrome extension id: $EXT_ID)"
