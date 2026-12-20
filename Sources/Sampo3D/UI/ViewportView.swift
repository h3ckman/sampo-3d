// SPDX-License-Identifier: MPL-2.0
#if canImport(SwiftUI)
import Observation
import SwiftUI

/// A 3D view's camera, gestures, and overlays around a renderer's drawing.
///
/// You supply the drawing (a Metal view, a `RealityView`, anything) as `content`, and a
/// ``ViewportRenderer`` that the viewport tells where to draw from. The viewport lays its
/// gesture layer over the drawing, so every 3D view navigates the same way (``ViewportInput``
/// lists the rules), and puts your `overlay` on top, positioned with the ``ViewportProxy``.
///
/// ```swift
/// @State private var camera: ViewportCamera?
///
/// ViewportView(camera: $camera, renderer: renderer) { _ in
///     MyMetalView(renderer: renderer)
/// } overlay: { viewport in
///     ViewportStandardOverlays(viewport)
/// }
/// ```
///
/// The camera is `nil` at the home view, which frames the renderer's bounds and refits as the
/// view changes size. Set the binding to move the camera; set it inside `withAnimation` to
/// animate the move (`withAnimation { camera = nil }` goes home).
public struct ViewportView<Content: View, Overlay: View>: View {
    @Binding private var camera: ViewportCamera?
    private let renderer: any ViewportRenderer
    private let attachContent: @MainActor (ViewportInput) -> Void
    private let contentID: ObjectIdentifier?
    private let onKeyPress: (@MainActor (ViewportInput.KeyPress) -> Bool)?
    private let content: (ViewportProxy) -> Content
    private let overlay: (ViewportProxy) -> Overlay

    @State private var model = ViewportState()
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @Environment(\.viewportObscuredInsets) private var obscured
    @Environment(\.viewportOptions) private var options

    /// Creates a viewport whose gestures only move the camera.
    ///
    /// - Parameters:
    ///   - camera: The camera; `nil` shows the home view.
    ///   - renderer: What draws `content`; the viewport calls it with every camera.
    ///   - onKeyPress: Keys for the app before the viewport's defaults (plain arrows orbit
    ///     unless you use them); return whether you handled the key.
    ///   - content: The drawing.
    ///   - overlay: Views drawn over the content, such as labels that follow the camera.
    public init(camera: Binding<ViewportCamera?>, renderer: some ViewportRenderer,
                onKeyPress: (@MainActor (ViewportInput.KeyPress) -> Bool)? = nil,
                @ViewBuilder content: @escaping (ViewportProxy) -> Content,
                @ViewBuilder overlay: @escaping (ViewportProxy) -> Overlay) {
        _camera = camera
        self.renderer = renderer
        attachContent = { _ in }
        contentID = nil
        self.onKeyPress = onKeyPress
        self.content = content
        self.overlay = overlay
    }

    /// Creates a viewport whose gestures can also grab, tap, and undo `interaction`'s objects
    /// and handles.
    public init<Interaction: ViewportManipulating>(
        camera: Binding<ViewportCamera?>, renderer: some ViewportRenderer, interaction: Interaction,
        onKeyPress: (@MainActor (ViewportInput.KeyPress) -> Bool)? = nil,
        @ViewBuilder content: @escaping (ViewportProxy) -> Content,
        @ViewBuilder overlay: @escaping (ViewportProxy) -> Overlay
    ) {
        _camera = camera
        self.renderer = renderer
        attachContent = { $0.setContent(interaction) }
        contentID = ObjectIdentifier(interaction)
        self.onKeyPress = onKeyPress
        self.content = content
        self.overlay = overlay
    }

    public var body: some View {
        let proxy = ViewportProxy(model: model)
        ZStack {
            content(proxy)
            ViewportInputLayer(state: ViewportInputLayerState(
                model: model, camera: $camera, renderer: renderer, attachContent: attachContent, contentID: contentID,
                reduceMotion: reduceMotion, obscured: obscured, options: options), onKeyPress: onKeyPress)
                .modifier(ViewportAccessibility(proxy: proxy))
            if Overlay.self != EmptyView.self {
                OverlayHost(proxy: proxy, overlay: overlay)
            }
        }
        .focusedSceneValue(\.viewport, proxy)
    }
}

extension ViewportView where Overlay == EmptyView {
    /// Creates a viewport without overlays whose gestures only move the camera.
    public init(camera: Binding<ViewportCamera?>, renderer: some ViewportRenderer,
                onKeyPress: (@MainActor (ViewportInput.KeyPress) -> Bool)? = nil,
                @ViewBuilder content: @escaping (ViewportProxy) -> Content) {
        self.init(camera: camera, renderer: renderer, onKeyPress: onKeyPress, content: content, overlay: { _ in EmptyView() })
    }

    /// Creates a viewport without overlays whose gestures can also grab `interaction`'s objects.
    public init<Interaction: ViewportManipulating>(
        camera: Binding<ViewportCamera?>, renderer: some ViewportRenderer, interaction: Interaction,
        onKeyPress: (@MainActor (ViewportInput.KeyPress) -> Bool)? = nil,
        @ViewBuilder content: @escaping (ViewportProxy) -> Content
    ) {
        self.init(camera: camera, renderer: renderer, interaction: interaction, onKeyPress: onKeyPress,
                  content: content, overlay: { _ in EmptyView() })
    }
}

/// The camera on screen and the commands that move it, for content, overlays, and menus.
///
/// Reading ``camera`` or calling ``project(_:)`` in a view's body redraws that view whenever
/// the camera moves; views that only call commands aren't redrawn.
@MainActor
public struct ViewportProxy {
    fileprivate let model: ViewportState

    /// The camera on screen now, animation and coasting frames included.
    public var camera: ViewportCamera { model.displayedCamera }

    /// The viewport's size in points.
    public var size: CGSize { model.size }

    /// Where a world point is on screen, in the viewport's coordinates; nil behind the camera.
    public func project(_ point: SIMD3<Float>) -> CGPoint? {
        model.displayedCamera.project(point, in: model.size)?.point
    }

    /// Back to the home view, animated unless Reduce Motion is on.
    public func reset() { model.input.reset() }

    /// Turns to one of the standard views, animated unless Reduce Motion is on.
    public func face(_ view: ViewportCamera.View) { model.input.face(view) }

    /// Moves the camera to show `bounds` whole, keeping its angles.
    public func fit(_ bounds: ViewportBounds) { model.input.fit(bounds) }

    /// Zooms by whole 1.15× steps (positive: closer).
    public func zoom(steps: Float) { model.input.zoom(steps: steps) }

    /// Orbits by angles in radians about the target.
    public func orbit(yaw: Float, pitch: Float) {
        var camera = model.input.displayedCamera
        camera.orbit(yaw: yaw, pitch: pitch)
        model.input.setCameraFromCommand(camera)
    }
}

extension ViewportInput {
    /// Sets the camera as a user command would (the app hears about it through `onChange`).
    func setCameraFromCommand(_ camera: ViewportCamera) {
        let notify = onChange
        setCamera(camera)
        notify?(camera)
    }
}

/// The input and what overlays observe of it.
@MainActor
@Observable
final class ViewportState {
    @ObservationIgnored let input = ViewportInput()
    @ObservationIgnored var contentID: ObjectIdentifier?
    var displayedCamera: ViewportCamera
    var size = CGSize(width: 1, height: 1)

    init() {
        displayedCamera = input.displayedCamera
        input.onDisplay = { [weak self] in self?.displayedCamera = $0 }
    }
}

/// Overlays in their own view, so only they redraw as the camera moves.
private struct OverlayHost<Overlay: View>: View {
    let proxy: ViewportProxy
    let overlay: (ViewportProxy) -> Overlay
    var body: some View { overlay(proxy) }
}

/// The gesture layer's settings, applied on every SwiftUI update.
@MainActor
struct ViewportInputLayerState {
    let model: ViewportState
    let camera: Binding<ViewportCamera?>
    let renderer: any ViewportRenderer
    let attachContent: @MainActor (ViewportInput) -> Void
    let contentID: ObjectIdentifier?
    let reduceMotion: Bool
    let obscured: EdgeInsets
    let options: ViewportOptions

    func apply(animated: Bool) {
        let input = model.input
        if input.renderer !== renderer { input.renderer = renderer }
        if model.contentID != contentID {
            model.contentID = contentID
            if contentID == nil { input.setContent(Optional<NoContent>.none) } else { attachContent(input) }
        }
        input.reduceMotion = reduceMotion
        input.allowsRoll = options.contains(.roll)
        input.undoTapsEnabled = options.contains(.undoTaps)
        input.obscured = ViewportInsets(top: obscured.top, left: obscured.leading, bottom: obscured.bottom,
                                        right: obscured.trailing)
        let binding = camera
        input.onChange = { binding.wrappedValue = $0 }
        input.refresh()
        input.setCamera(binding.wrappedValue, animated: animated)
    }
}

/// A placeholder content type for clearing a viewport's content.
@MainActor
final class NoContent: ViewportManipulating {
    func hitTest(_ point: CGPoint, camera: ViewportCamera, in size: CGSize) -> ViewportHit<Never, Never> { .nothing }
    func beginDrag(_ target: ViewportDragTarget<Never, Never>, at point: CGPoint, precision: ViewportDragPrecision) {}
    func continueDrag(to point: CGPoint, snapping: Bool) {}
    func endDrag() {}
}

// MARK: Options and covered edges

/// Gestures an app turns on for the viewports inside a view.
public struct ViewportOptions: OptionSet, Hashable, Sendable {
    public let rawValue: Int
    public init(rawValue: Int) { self.rawValue = rawValue }
    /// Twisting two fingers rolls the camera.
    public static let roll = ViewportOptions(rawValue: 1 << 0)
    /// Two- and three-finger taps undo and redo.
    public static let undoTaps = ViewportOptions(rawValue: 1 << 1)
}

extension EnvironmentValues {
    @Entry var viewportObscuredInsets = EdgeInsets()
    @Entry var viewportOptions: ViewportOptions = []
}

extension View {
    /// Tells viewports inside this view how much of each edge other interface covers (a
    /// phone's bottom sheet, say), so their home view fits the part that stays visible.
    public func viewportObscuredInsets(_ insets: EdgeInsets) -> some View {
        environment(\.viewportObscuredInsets, insets)
    }

    /// Turns on optional gestures for viewports inside this view.
    public func viewportOptions(_ options: ViewportOptions) -> some View {
        environment(\.viewportOptions, options)
    }
}

// MARK: Names

extension ViewportCamera.View {
    /// The view's name for menus.
    public var localizedName: String {
        switch self {
        case .iso: String(localized: "Default View", bundle: .module, comment: "Camera view")
        case .top: String(localized: "Top", bundle: .module, comment: "Camera view")
        case .bottom: String(localized: "Bottom", bundle: .module, comment: "Camera view")
        case .front: String(localized: "Front", bundle: .module, comment: "Camera view")
        case .rear: String(localized: "Rear", bundle: .module, comment: "Camera view")
        case .left: String(localized: "Left", bundle: .module, comment: "Camera view")
        case .right: String(localized: "Right", bundle: .module, comment: "Camera view")
        }
    }
}
#endif
