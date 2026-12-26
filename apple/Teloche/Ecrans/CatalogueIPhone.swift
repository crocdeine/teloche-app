// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

#if os(iOS)
import SwiftUI

enum PageCatalogue: String {
    case films, series
}

/// Onglet « Films et séries » de l'iPhone : la barre du bas a déjà cinq onglets, le maximum.
struct CatalogueIPhone: View {
    @SceneStorage("catalogue.page") private var page = PageCatalogue.films

    var body: some View {
        switch page {
        case .films: VitrineFilms()
        case .series: VitrineSeries()
        }
    }
}

/// Sélecteur sous le titre, le même sur les deux pages.
struct SelecteurCatalogue: View {
    @SceneStorage("catalogue.page") private var page = PageCatalogue.films

    var body: some View {
        Picker("Catalogue", selection: $page) {
            Text("Films").tag(PageCatalogue.films)
            Text("Séries").tag(PageCatalogue.series)
        }
        .pickerStyle(.segmented)
        .labelsHidden()
    }
}
#endif
