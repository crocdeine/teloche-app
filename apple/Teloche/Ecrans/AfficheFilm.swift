import SwiftUI

/// La session ne partage ni le cache disque ni les cookies de l’application.
struct AfficheFilm: View {
    let adresse: String?
    var titreDeRepli: String?
    var fondu = false
    /// Appelé quand l'image manque ou ne se charge pas (affiche de secours à chercher).
    var echec: (() -> Void)?
    @Environment(\.accessibilityReduceMotion) private var reduire
    @State private var image: Image?
    @State private var imageID = 0
    private static let session: URLSession = {
        let configuration = URLSessionConfiguration.ephemeral
        configuration.urlCache = nil
        configuration.httpCookieStorage = nil
        configuration.urlCredentialStorage = nil
        configuration.httpMaximumConnectionsPerHost = 3
        return URLSession(configuration: configuration)
    }()
    /// Images déjà reçues, en mémoire seulement (rien sur le disque) : la fiche préparée à l'avance
    /// les affiche aussitôt.
    private static let memoire: NSCache<NSString, NSData> = {
        let c = NSCache<NSString, NSData>()
        c.countLimit = 200
        return c
    }()

    /// Télécharge ces images à l'avance (en parallèle), pour un affichage sans attente.
    static func precharger(_ adresses: [String?]) async {
        await withTaskGroup(of: Void.self) { groupe in
            for case let a? in adresses { groupe.addTask { _ = await donnees(a) } }
        }
    }

    private static func donnees(_ adresse: String) async -> Data? {
        if let d = memoire.object(forKey: adresse as NSString) { return d as Data }
        guard let url = URL(string: adresse), ["https", "http"].contains(url.scheme?.lowercased()),
              url.user == nil, url.password == nil,
              let (data, response) = try? await session.data(from: url),
              (response as? HTTPURLResponse)?.statusCode == 200 else { return nil }
        memoire.setObject(data as NSData, forKey: adresse as NSString)
        return data
    }

    var body: some View {
        Group {
            if let titreDeRepli {
                if let image {
                    image.resizable().scaledToFit().frame(maxWidth: 360, maxHeight: Jetons.Espace.xxl)
                        .accessibilityLabel(titreDeRepli)
                } else {
                    Text(titreDeRepli).font(.largeTitle.bold())
                }
            } else {
                Jetons.Couleur.surface
                    .overlay {
                        if let image { image.resizable().scaledToFill().id(imageID).transition(.opacity) }
                        else { Image(systemName: "film").foregroundStyle(.secondary) }
                    }
                    .clipped()
                    .accessibilityHidden(true)
            }
        }
        .task(id: adresse) {
            if !fondu { image = nil }
            let deja = adresse.map { Self.memoire.object(forKey: $0 as NSString) != nil } ?? false
            guard let adresse, let data = await Self.donnees(adresse), !Task.isCancelled else {
                if !Task.isCancelled { echec?() }
                return
            }
            #if os(macOS)
            guard let native = NSImage(data: data) else { return }
            let nouvelle = Image(nsImage: native)
            #else
            guard let native = UIImage(data: data) else { return }
            let nouvelle = Image(uiImage: native)
            #endif
            withAnimation(fondu && !reduire && !deja ? .easeInOut(duration: Jetons.Animation.lente) : nil) {
                image = nouvelle
                imageID += 1
            }
        }
    }
}

extension Film: Identifiable {
    public var id: String { "\(source)-\(vodId)" }

    var descriptionCourte: String {
        [annee.map(String.init), genre.map(traduit), plateforme, note.map { "★ " + $0.formatted(.number.precision(.fractionLength(1))) }]
            .compactMap { $0 }.joined(separator: " · ")
    }
}
