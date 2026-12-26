#!/usr/bin/env bash
# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.
#
# Compile le cœur Rust et fabrique le pont Swift (UniFFI).
# Résultat (ignoré par Git) :
#   coeur/target/<cible>/release/libteloche_coeur.a   bibliothèque liée par Xcode (Mac ou iPhone)
#   apple/Generated/                          code Swift, en-tête C, module.modulemap
# Xcode lance ce script avant chaque compilation ; on peut aussi le lancer à la main :
#   bash outils/construire-coeur.sh
set -euo pipefail

cd "$(dirname "$0")/../coeur"
SORTIE="../apple/Generated"

# Xcode ne lit pas le profil du terminal : on retrouve cargo s'il manque.
command -v cargo >/dev/null || source "$HOME/.zshenv" 2>/dev/null || true
command -v cargo >/dev/null || { echo "error: cargo introuvable (Rust installé ?)"; exit 1; }

# Une architecture par plateforme : Mac Apple Silicon, iPhone réel (PLATFORM_NAME=iphoneos)
# ou simulateur d'iPhone sur Mac Apple Silicon (iphonesimulator).
# Limite : pas de Mac Intel ; XCFramework s'il devient nécessaire.
CIBLE="aarch64-apple-darwin"
[[ "${PLATFORM_NAME:-}" == "iphoneos" ]] && CIBLE="aarch64-apple-ios"
[[ "${PLATFORM_NAME:-}" == "iphonesimulator" ]] && CIBLE="aarch64-apple-ios-sim"
cargo build --release --lib --target "$CIBLE" --quiet
BIBLIO="target/$CIBLE/release/libteloche_coeur.a"

mkdir -p "$SORTIE"
# Le générateur tourne sur le Mac : on retire les réglages iPhone posés par Xcode.
env -u IPHONEOS_DEPLOYMENT_TARGET -u PLATFORM_NAME SDKROOT="$(xcrun --sdk macosx --show-sdk-path)" \
  cargo run --quiet --features bindgen --bin uniffi-bindgen -- \
  generate --library "$BIBLIO" --language swift --out-dir "$SORTIE" >/dev/null
# Xcode trouve le module C par ce nom fixe.
mv -f "$SORTIE/teloche_coeurFFI.modulemap" "$SORTIE/module.modulemap"
