#!/usr/bin/env bash
# Signs a macOS binary with the Developer ID certificate and notarizes it.
# A bare binary cannot be stapled: Gatekeeper looks the ticket up online.
#
# Usage: .github/scripts/sign-macos.sh <binary>
#   SIGNING_IDENTITY  name of the certificate
#   SKIP_NOTARIZE=1   local check: sign from the login keychain, contact only
#                     Apple's timestamp server
# In CI these come from GitHub secrets:
#   MACOS_CERT_P12, APPLE_API_KEY_P8 (base64), MACOS_CERT_PASSWORD,
#   APPLE_API_KEY_ID, APPLE_API_ISSUER
set -euo pipefail

BINARY="${1:?usage: sign-macos.sh <binary>}"
: "${SIGNING_IDENTITY:?missing SIGNING_IDENTITY}"

sign() {
  codesign --force --timestamp --options runtime \
    --identifier ch.dambox.jqtrace --sign "$SIGNING_IDENTITY" "$@" "$BINARY"
  codesign --verify --strict --verbose=2 "$BINARY"
}

if [[ "${SKIP_NOTARIZE:-}" == 1 ]]; then
  sign
  echo "Signed, not notarized: $BINARY"
  exit 0
fi

: "${MACOS_CERT_P12:?missing secret MACOS_CERT_P12}"
: "${MACOS_CERT_PASSWORD:?missing secret MACOS_CERT_PASSWORD}"
: "${APPLE_API_KEY_P8:?missing secret APPLE_API_KEY_P8}"
: "${APPLE_API_KEY_ID:?missing secret APPLE_API_KEY_ID}"
: "${APPLE_API_ISSUER:?missing secret APPLE_API_ISSUER}"

umask 077
WORK="$(mktemp -d)"
KEYCHAIN="$WORK/signing.keychain-db"
cleanup() {
  security delete-keychain "$KEYCHAIN" 2>/dev/null || true
  rm -rf "$WORK"
}
trap cleanup EXIT

printf '%s' "$MACOS_CERT_P12" | base64 --decode > "$WORK/cert.p12"
printf '%s' "$APPLE_API_KEY_P8" | base64 --decode > "$WORK/key.p8"

KEYCHAIN_PASSWORD="$(openssl rand -hex 24)"
security create-keychain -p "$KEYCHAIN_PASSWORD" "$KEYCHAIN"
security set-keychain-settings -lut 3600 "$KEYCHAIN"
security unlock-keychain -p "$KEYCHAIN_PASSWORD" "$KEYCHAIN"
security import "$WORK/cert.p12" -P "$MACOS_CERT_PASSWORD" \
  -T /usr/bin/codesign -t cert -f pkcs12 -k "$KEYCHAIN"
security set-key-partition-list -S apple-tool:,apple:,codesign: \
  -s -k "$KEYCHAIN_PASSWORD" "$KEYCHAIN" > /dev/null
# codesign builds the certificate chain from the search list.
security list-keychains -d user -s "$KEYCHAIN" login.keychain-db

sign --keychain "$KEYCHAIN"

ditto -c -k "$BINARY" "$WORK/jqtrace.zip"
AUTH=(--key "$WORK/key.p8" --key-id "$APPLE_API_KEY_ID" --issuer "$APPLE_API_ISSUER")
xcrun notarytool submit "$WORK/jqtrace.zip" "${AUTH[@]}" \
  --wait --timeout 45m --output-format json > "$WORK/result.json"
cat "$WORK/result.json"
STATUS="$(plutil -extract status raw -o - "$WORK/result.json")"
if [[ "$STATUS" != Accepted ]]; then
  ID="$(plutil -extract id raw -o - "$WORK/result.json")"
  xcrun notarytool log "$ID" "${AUTH[@]}" || true
  echo "Notarization failed: $STATUS" >&2
  exit 1
fi
echo "Signed and notarized: $BINARY"
