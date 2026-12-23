// SPDX-License-Identifier: MPL-2.0
import SwiftUI
import Sampo3D

/// Viewing 3D models on iPhone and iPad: open a model, navigate it the Sampo3D way, select
/// and arrange its parts on a plate, then share a snapshot or a USDZ for AR Quick Look.
@main
struct ViewingModelsApp: App {
    init() {
        #if DEBUG
        // Debug builds only: `-MemoryProbe run` measures this device's memory limit
        // (MemoryProbe.swift, h3ckman/sampo-3d#81).
        MemoryProbe.launch()
        #endif
    }

    var body: some Scene {
        WindowGroup {
            ContentView()
        }
        .commands { ViewportCommands() }
    }
}
