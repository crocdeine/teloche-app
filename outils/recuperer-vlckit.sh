#!/usr/bin/env bash
# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.
#
# Télécharge VLCKit pour macOS et MobileVLCKit pour iPhone (binaires officiels de VideoLAN,
# LGPL-2.1), dans une version figée, et refuse un fichier si son empreinte diffère.
# Résultat : apple/Frameworks/VLCKit.xcframework et MobileVLCKit.xcframework (ignorés par Git).
# MobileVLCKit : parties iPhone réel et simulateur (essais de l'app sur le Mac).
#
#   bash outils/recuperer-vlckit.sh
set -euo pipefail

VERSION="3.7.3"
ARCHIVE="VLCKit-3.7.3-319ed2c0-79128878.tar.xz"
ADRESSE="https://download.videolan.org/pub/cocoapods/prod/$ARCHIVE"
# Empreinte relevée le 2026-12-09 au premier téléchargement (VideoLAN n'en publie pas).
SHA256="019afdae4e2e2d0f3ac325fac8f7ba0af25dca70b9d157df7d60db88e0be8e5d"

cd "$(dirname "$0")/.."
DEST="apple/Frameworks"
MARQUE="$DEST/.vlckit-version"

TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

# --- iPhone : MobileVLCKit ---
MARQUE_IOS="$DEST/.mobilevlckit-version"
ARCHIVE_IOS="MobileVLCKit-3.7.3-319ed2c0-79128878.tar.xz"
SHA256_IOS="0d04059906962ddc9a7bd1ebaa12e1f9ae85eb2466116a97a2f46886dd27a0a9" # relevée le 2026-12-10
if [[ -d "$DEST/MobileVLCKit.xcframework" && "$(cat "$MARQUE_IOS" 2>/dev/null)" == "$VERSION+simulateur" ]]; then
  echo "MobileVLCKit $VERSION déjà présent dans $DEST"
else
  echo "Téléchargement de MobileVLCKit $VERSION (environ 250 Mo)…"
  curl -fL --progress-bar -o "$TMP/$ARCHIVE_IOS" "https://download.videolan.org/pub/cocoapods/prod/$ARCHIVE_IOS"
  echo "$SHA256_IOS  $TMP/$ARCHIVE_IOS" | shasum -a 256 -c - >/dev/null \
    || { echo "ERREUR : empreinte différente, fichier refusé." >&2; exit 1; }
  tar -xJf "$TMP/$ARCHIVE_IOS" -C "$TMP"
  rm "$TMP/$ARCHIVE_IOS"
  X="$TMP/MobileVLCKit-binary/MobileVLCKit.xcframework"
  mkdir -p "$DEST"
  rm -rf "$DEST/MobileVLCKit.xcframework"
  mv "$X" "$DEST/"
  echo "$VERSION+simulateur" > "$MARQUE_IOS"
  echo "MobileVLCKit $VERSION installé dans $DEST (empreinte vérifiée)."
fi

# --- Mac : VLCKit ---
if [[ -d "$DEST/VLCKit.xcframework" && "$(cat "$MARQUE" 2>/dev/null)" == "$VERSION" ]]; then
  echo "VLCKit $VERSION déjà présent dans $DEST"
  exit 0
fi

echo "Téléchargement de VLCKit $VERSION (environ 90 Mo)…"
curl -fL --progress-bar -o "$TMP/$ARCHIVE" "$ADRESSE"

echo "$SHA256  $TMP/$ARCHIVE" | shasum -a 256 -c - >/dev/null \
  || { echo "ERREUR : empreinte différente, fichier refusé." >&2; exit 1; }

tar -xJf "$TMP/$ARCHIVE" -C "$TMP"
mkdir -p "$DEST"
rm -rf "$DEST/VLCKit.xcframework"
mv "$TMP/VLCKit - binary package/VLCKit.xcframework" "$DEST/"
cp "$TMP/VLCKit - binary package/COPYING.txt" "$DEST/VLCKit-COPYING.txt"
echo "$VERSION" > "$MARQUE"
echo "VLCKit $VERSION installé dans $DEST (empreinte vérifiée)."
