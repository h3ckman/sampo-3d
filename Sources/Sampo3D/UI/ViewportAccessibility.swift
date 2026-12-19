// SPDX-License-Identifier: MPL-2.0
#if canImport(SwiftUI)
import SwiftUI

/// VoiceOver and Full Keyboard Access for the viewport: one element that says where the
/// camera looks from, with actions for every camera command.
struct ViewportAccessibility: ViewModifier {
    let proxy: ViewportProxy
    @Environment(\.viewportAccessibilityLabel) private var label

    func body(content: Content) -> some View {
        content
            .accessibilityElement()
            .accessibilityLabel(label ?? Text("3D View", bundle: .module, comment: "Accessibility label"))
            .accessibilityValue(proxy.camera.accessibilityDescription)
            .accessibilityAddTraits(.allowsDirectInteraction)
            .accessibilityAdjustableAction { direction in
                proxy.orbit(yaw: (direction == .increment ? -1 : 1) * ViewportCamera.orbitStep, pitch: 0)
            }
            .accessibilityAction(named: Text("Rotate Up", bundle: .module, comment: "Accessibility action")) {
                proxy.orbit(yaw: 0, pitch: ViewportCamera.orbitStep)
            }
            .accessibilityAction(named: Text("Rotate Down", bundle: .module, comment: "Accessibility action")) {
                proxy.orbit(yaw: 0, pitch: -ViewportCamera.orbitStep)
            }
            .accessibilityAction(named: Text("Zoom In", bundle: .module, comment: "Accessibility action")) {
                proxy.zoom(steps: 1)
            }
            .accessibilityAction(named: Text("Zoom Out", bundle: .module, comment: "Accessibility action")) {
                proxy.zoom(steps: -1)
            }
            .accessibilityAction(named: Text("Reset View", bundle: .module, comment: "Accessibility action")) {
                proxy.reset()
            }
            .accessibilityActions {
                ForEach(ViewportCamera.View.allCases.filter { $0 != .iso }, id: \.self) { view in
                    Button(view.localizedName) { proxy.face(view) }
                }
            }
    }
}

extension ViewportCamera {
    /// "Front, 30° above, 250 mm away", for VoiceOver.
    public var accessibilityDescription: String {
        let degrees = Int((abs(pitch) * 180 / .pi).rounded())
        let elevation = pitch >= 0
            ? String(localized: "\(degrees)° above", bundle: .module, comment: "Camera elevation")
            : String(localized: "\(degrees)° below", bundle: .module, comment: "Camera elevation")
        let away = Measurement(value: Double(distance), unit: UnitLength.millimeters)
            .formatted(.measurement(width: .abbreviated, usage: .asProvided, numberFormatStyle: .number.precision(.fractionLength(0))))
        let view = nearestView == .iso ? ViewportCamera.View.front.localizedName : nearestView.localizedName
        return String(localized: "\(view), \(elevation), \(away) away", bundle: .module, comment: "Camera description")
    }
}

extension EnvironmentValues {
    @Entry var viewportAccessibilityLabel: Text?
}

extension View {
    /// What VoiceOver calls the viewports inside this view ("3D View" by default).
    public func viewportAccessibilityLabel(_ label: Text) -> some View {
        environment(\.viewportAccessibilityLabel, label)
    }
}

// MARK: Menu commands

extension FocusedValues {
    /// The viewport in the focused scene, for menu commands.
    @Entry public var viewport: ViewportProxy?
}

/// A View menu for the focused viewport: zoom, reset, and the standard views.
///
/// ```swift
/// WindowGroup { ContentView() }
///     .commands { ViewportCommands() }
/// ```
public struct ViewportCommands: Commands {
    @FocusedValue(\.viewport) private var viewport

    public init() {}

    public var body: some Commands {
        CommandMenu(Text("View", bundle: .module, comment: "Menu")) {
            Button(String(localized: "Zoom In", bundle: .module, comment: "Menu command")) { viewport?.zoom(steps: 1) }
                .keyboardShortcut("+", modifiers: .command)
            Button(String(localized: "Zoom Out", bundle: .module, comment: "Menu command")) { viewport?.zoom(steps: -1) }
                .keyboardShortcut("-", modifiers: .command)
            Button(String(localized: "Reset View", bundle: .module, comment: "Menu command")) { viewport?.reset() }
                .keyboardShortcut("0", modifiers: .command)
            Divider()
            ForEach(ViewportCamera.View.allCases.filter { $0 != .iso }, id: \.self) { view in
                Button(view.localizedName) { viewport?.face(view) }
            }
        }
    }
}
#endif
