// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import SwiftUI

/// Rayons de la page Chaînes, à poser dans une pile paresseuse : Favoris, Récentes (option de Réglages), puis ceux
/// de chaque pays, sous un en-tête repliable s'il y a plusieurs pays ; « Autres pays » ferme la page.
struct RayonsParPays<Ligne: View>: View {
    let rayons: [RayonChaines]
    @ViewBuilder let ligne: (RayonChaines) -> Ligne
    @AppStorage("recentes") private var recentesActives = false
    @AppStorage("chaines.paysDeplies") private var choix: String?

    var body: some View {
        let pays = RayonChaines.pays(de: rayons)
        let deplies = RayonChaines.paysDeplies(choix, parmi: pays)
        ForEach(rayons.filter { $0.pays == nil && (recentesActives || $0.id != RayonChaines.recentes) }, content: ligne)
        ForEach(pays, id: \.self) { code in
            if pays.count > 1 { entete(code, deplies: deplies) }
            if pays.count == 1 || deplies.contains(code) { ForEach(rayons.filter { $0.pays == code }, content: ligne) }
        }
        ForEach(rayons.filter { $0.pays == RayonChaines.ailleurs }, content: ligne)
    }

    private func entete(_ code: String, deplies: [String]) -> some View {
        let ouvert = deplies.contains(code)
        return Button {
            choix = (ouvert ? deplies.filter { $0 != code } : deplies + [code]).joined(separator: ",")
        } label: {
            HStack {
                Text(Modele.nomPays(code)).lineLimit(1)
                Spacer(minLength: 0)
                Image(systemName: "chevron.right").rotationEffect(.degrees(ouvert ? 90 : 0)).accessibilityHidden(true)
            }
            #if os(macOS)
            .font(.footnote.weight(.semibold))
            .padding(.horizontal, Jetons.Espace.s)
            .padding(.top, Jetons.Espace.m)
            .padding(.bottom, Jetons.Espace.xs)
            #else
            .font(.headline)
            .frame(minHeight: 44)
            #endif
            .foregroundStyle(Jetons.Couleur.texteSecondaire)
            .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .accessibilityAddTraits(.isHeader)
        .accessibilityValue(ouvert ? "Déplié" : "Replié")
    }
}

/// Catégories ou Bouquets.
struct ChoixRangement: View {
    @AppStorage(RangementChaines.cle) private var rangement = RangementChaines.categories

    var body: some View {
        Picker("Rangement des chaînes", selection: $rangement) {
            ForEach(RangementChaines.allCases, id: \.self) { Text($0.titre).tag($0) }
        }
        .pickerStyle(.segmented)
        .labelsHidden()
    }
}
