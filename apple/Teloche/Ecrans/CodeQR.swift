// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import SwiftUI

#if os(macOS)
import CoreImage.CIFilterBuiltins

struct QRJumelageMac: View {
    private static let contexte = CIContext()
    let code: CodeQRJumelage

    var body: some View {
        if let image = fabriquerImage() {
            Image(decorative: image, scale: 1)
                .interpolation(.none)
                .resizable()
                .scaledToFit()
                .frame(width: 152, height: 152)
                .padding(14)
                .background(.white)
                .accessibilityLabel("QR code de jumelage")
                .privacySensitive()
        }
    }

    private func fabriquerImage() -> CGImage? {
        let filtre = CIFilter.qrCodeGenerator()
        filtre.message = Data(code.texte.utf8)
        return filtre.outputImage.flatMap { Self.contexte.createCGImage($0, from: $0.extent) }
    }
}
#elseif os(iOS)
import VisionKit

struct ScanQRJumelage: UIViewControllerRepresentable {
    let scanner: (CodeQRJumelage) -> Void
    let indisponible: () -> Void

    static var prisEnCharge: Bool { DataScannerViewController.isSupported }
    static var disponible: Bool { DataScannerViewController.isAvailable }

    func makeCoordinator() -> Coordinateur { Coordinateur(scanner: scanner, indisponible: indisponible) }

    func makeUIViewController(context: Context) -> DataScannerViewController {
        let camera = DataScannerViewController(recognizedDataTypes: [.barcode(symbologies: [.qr])])
        let coordinateur = context.coordinator
        camera.delegate = coordinateur
        Task { @MainActor [weak camera, weak coordinateur] in
            guard let camera, let coordinateur, coordinateur.actif else { return }
            do { try camera.startScanning() }
            catch { coordinateur.signalerIndisponibilite() }
        }
        return camera
    }

    func updateUIViewController(_ camera: DataScannerViewController, context: Context) {}

    static func dismantleUIViewController(_ camera: DataScannerViewController, coordinator: Coordinateur) {
        coordinator.actif = false
        camera.stopScanning()
    }

    @MainActor
    final class Coordinateur: NSObject, DataScannerViewControllerDelegate {
        var actif = true
        private let scanner: (CodeQRJumelage) -> Void
        private let indisponible: () -> Void

        init(scanner: @escaping (CodeQRJumelage) -> Void, indisponible: @escaping () -> Void) {
            self.scanner = scanner
            self.indisponible = indisponible
        }

        func dataScanner(_ camera: DataScannerViewController, didAdd items: [RecognizedItem], allItems: [RecognizedItem]) {
            guard actif else { return }
            for item in items {
                guard case .barcode(let code) = item, let texte = code.payloadStringValue,
                      let jumelage = CodeQRJumelage(texte: texte) else { continue }
                actif = false
                camera.stopScanning()
                scanner(jumelage)
                return
            }
        }

        func dataScanner(_ camera: DataScannerViewController, becameUnavailableWithError erreur: DataScannerViewController.ScanningUnavailable) {
            signalerIndisponibilite()
        }

        func signalerIndisponibilite() {
            guard actif else { return }
            actif = false
            indisponible()
        }
    }
}
#endif
