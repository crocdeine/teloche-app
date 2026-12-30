// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

#if os(macOS)
import SwiftUI

/// Ligne de la colonne de gauche : destination du menu ou rayon de la page Chaînes. La choisie est en gris.
struct LigneLateraleMac: View {
    let titre: Text
    var icone: String?
    var nombre: Int?
    let choisie: Bool
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            HStack(spacing: Jetons.Espace.s) {
                if let icone { Label { titre } icon: { Image(systemName: icone) } } else { titre }
                Spacer(minLength: 0)
                if let nombre {
                    Text(nombre, format: .number)
                        .font(.footnote).monospacedDigit()
                        .foregroundStyle(Jetons.Couleur.texteSecondaire)
                        .accessibilityLabel("\(nombre) chaînes")
                }
            }
            .lineLimit(1)
            .padding(Jetons.Espace.s)
            .background(choisie ? Jetons.Couleur.separateur : .clear, in: .rect(cornerRadius: Jetons.Rayon.petit))
            .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .accessibilityAddTraits(choisie ? .isSelected : [])
    }
}

/// Rayons de la page Chaînes, sous le menu.
struct RayonsMac: View {
    let rayons: [RayonChaines]
    let choisi: String?
    let ouvrir: (String) -> Void

    var body: some View {
        VStack(spacing: Jetons.Espace.s) {
            Divider()
            ChoixRangement()
            ScrollView {
                LazyVStack(spacing: Jetons.Espace.xs) {
                    RayonsParPays(rayons: rayons) { rayon in
                        LigneLateraleMac(titre: Text(rayon.titre), nombre: rayon.nombre, choisie: rayon.id == choisi) { ouvrir(rayon.id) }
                    }
                }
            }
        }
        .padding(.horizontal, Jetons.Espace.s)
    }
}
#endif
