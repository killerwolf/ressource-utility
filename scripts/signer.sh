#!/usr/bin/env bash
# Signe (Developer ID), fait vérifier par Apple (notarisation) et agrafe le ticket.
# Usage : scripts/signer.sh <entrée.zip> <sortie.zip>
# Variables : SIGN_IDENTITY (empreinte SHA-1 du certificat), SIGN_KEYCHAIN (facultatif),
#             NOTARY_KEY (chemin du .p8), NOTARY_KEY_ID, NOTARY_ISSUER
# Aucun secret n'est lu dans le dépôt ni écrit dans la sortie.
set -euo pipefail

IN=${1:?zip en entrée}
OUT=${2:?zip en sortie}
: "${SIGN_IDENTITY:?}" "${NOTARY_KEY:?}" "${NOTARY_KEY_ID:?}" "${NOTARY_ISSUER:?}"

TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT
ditto -x -k "$IN" "$TMP/app"
APP="$TMP/app/Ressource Utility.app"

ARGS=(--force --options runtime --timestamp -s "$SIGN_IDENTITY")
if [ -n "${SIGN_KEYCHAIN:-}" ]; then ARGS+=(--keychain "$SIGN_KEYCHAIN"); fi
codesign "${ARGS[@]}" "$APP"
codesign --verify --strict "$APP"

ditto -c -k --keepParent "$APP" "$TMP/envoi.zip"
xcrun notarytool submit "$TMP/envoi.zip" --wait --timeout 30m \
    --key "$NOTARY_KEY" --key-id "$NOTARY_KEY_ID" --issuer "$NOTARY_ISSUER" | tee "$TMP/avis.txt"
grep -q "status: Accepted" "$TMP/avis.txt" || { echo "Refusé par Apple" >&2; exit 1; }

xcrun stapler staple "$APP"
xcrun stapler validate "$APP"
spctl --assess --type execute -vv "$APP" 2>&1 | grep -E "accepted|source="
rm -f "$OUT"
ditto -c -k --keepParent "$APP" "$OUT"
echo "Prêt : $OUT"
