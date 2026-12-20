// SPDX-License-Identifier: MPL-2.0
import Foundation
#if canImport(CoreGraphics)
import CoreGraphics
#endif

/// The gesture layer of a 3D view: turns touches, Pencil, pointer, trackpad, and keys into
/// camera moves or into drags of the content, by one set of rules for every view.
///
/// ``ViewportView`` calls this class from UIKit and AppKit; it has no UI framework in it, so
/// the rules are the same on every platform and run in tests on Linux. Points are the view's,
/// with the origin at the top-left corner and y growing downward. `docs/spec.md` states the
/// rules and numbers, with test vectors.
///
/// - **One finger** (or the primary button): a drag that starts on a handle drives it, on the
///   selected object moves it, anywhere else orbits around the point under the finger (the
///   view's center over empty space). What it grabs is decided from where the finger came
///   down. ⌥ with the primary button always orbits.
/// - **Long press:** picks up any object (on empty space it does nothing).
/// - **Apple Pencil:** grabs any object or handle, finely, alongside a finger, so fingers can
///   navigate while the Pencil works; hovering shows what it would grab.
/// - **Two fingers:** pan (the point under them stays under them) and pinch zoom toward them,
///   together; twisting rolls only with ``allowsRoll``. They take over from a one-finger orbit
///   but never interrupt a finger dragging content.
/// - **Taps:** a tap selects; a double tap fits the object under it, or goes home on empty
///   space; two- and three-finger taps undo and redo when ``undoTapsEnabled``.
/// - **Feel:** orbits and pans coast to a stop after a flick; Reduce Motion turns coasting and
///   animated transitions off.
/// - **Pointer and keys:** secondary or middle drag pans; the wheel zooms 1.15× a notch toward
///   the pointer; trackpad scrolling pans; ⇧ held while dragging turns snapping off. Arrows
///   orbit 15° unless the app uses them (to nudge, say), ⌥ arrows always orbit, ⇧ arrows pan
///   5 % of the distance, ⌘+ and ⌘− zoom, ⌘0 goes home.
///
/// The camera is `nil` while it's at the home view: then it refits whenever the view, the
/// covered edges, or the renderer's bounds change, until a gesture moves it.
@MainActor
public final class ViewportInput {
    /// Where a drag comes from.
    public enum DragSource: Hashable, Sendable {
        /// One finger.
        case touch
        /// Apple Pencil.
        case pencil
        /// The primary mouse button, or a trackpad click.
        case primaryButton
        /// The secondary or middle mouse button.
        case secondaryButton
        /// One finger after a long press (0.35 s).
        case longPress
    }

    /// A key, with the modifiers held.
    public struct KeyPress: Hashable, Sendable {
        public enum Key: Hashable, Sendable {
            case upArrow, downArrow, leftArrow, rightArrow, home, end
            case character(String)
        }

        public struct Modifiers: OptionSet, Hashable, Sendable {
            public let rawValue: Int
            public init(rawValue: Int) { self.rawValue = rawValue }
            public static let shift = Modifiers(rawValue: 1 << 0)
            public static let control = Modifiers(rawValue: 1 << 1)
            public static let option = Modifiers(rawValue: 1 << 2)
            public static let command = Modifiers(rawValue: 1 << 3)
        }

        public var key: Key
        public var modifiers: Modifiers
        public init(_ key: Key, modifiers: Modifiers = []) {
            self.key = key
            self.modifiers = modifiers
        }
    }

    public init() {
        home = Self.emptyHome
        displayedCamera = home
    }

    // MARK: Configuration

    /// Draws each camera the input shows, and says what the home view frames.
    public weak var renderer: (any ViewportRenderer)? {
        didSet { refresh() }
    }

    /// The view's size in points.
    public var viewSize = CGSize(width: 1, height: 1) {
        didSet { if viewSize.width != oldValue.width || viewSize.height != oldValue.height { refresh() } }
    }

    /// Points covered by other interface at each edge; the home view fits the rest.
    public var obscured = ViewportInsets.zero {
        didSet { if obscured != oldValue { refresh() } }
    }

    /// Jumps instead of animating, and stops instead of coasting (the system's Reduce Motion).
    public var reduceMotion = false {
        didSet { if reduceMotion { stopInertia() } }
    }

    /// Whether twisting two fingers rolls the camera. Off by default: fabrication views stay level.
    public var allowsRoll = false

    /// Whether two- and three-finger taps undo and redo.
    public var undoTapsEnabled = false

    /// Called when a gesture or key sets the camera (`nil`: back at the home view). Write it to
    /// your state here; changes you make with ``setCamera(_:animated:)`` don't call it.
    public var onChange: (@MainActor (ViewportCamera?) -> Void)?

    /// Called with every camera shown, animation and coasting frames and home refits included
    /// (overlays that follow the camera use it).
    public var onDisplay: (@MainActor (ViewportCamera) -> Void)?

    /// The content whose objects and handles drags can grab; nil when everything orbits.
    public func setContent<Content: ViewportManipulating>(_ content: Content?) {
        guard let content else { self.content = nil; return }
        self.content = ErasedContent(content)
    }

    // MARK: State

    /// The camera, or `nil` at the home view.
    public private(set) var camera: ViewportCamera?

    /// The camera on screen now, animation frames included.
    public private(set) var displayedCamera: ViewportCamera

    /// The home view for the current renderer bounds, view size, and covered edges.
    public private(set) var home: ViewportCamera

    /// Whether a reset, a fit, or a turn to a standard view is animating.
    public var isAnimating: Bool { animation != nil }

    /// Whether the camera is coasting after a flick.
    public var isCoasting: Bool { inertia != nil }

    /// The distances zooming may reach.
    public var distanceLimits: ClosedRange<Float> { ViewportCamera.distanceLimits(home: home.distance) }

    /// Runs animations and coasting on their own; tests turn it off and step them.
    var runsTimers = true

    private var content: ErasedContent?
    private var drags: [DragSource: Drag] = [:]
    private var pinch: Pinch?
    private var animation: Task<Void, Never>?
    private var inertia: Inertia?
    private var inertiaTask: Task<Void, Never>?

    private enum Drag {
        case content
        case orbit(anchor: CGPoint, from: ViewportCamera, pivot: SIMD3<Float>?)
        case pan(anchor: CGPoint, from: ViewportCamera, depth: Float)
        case ignored
    }

    private enum Pinch {
        case camera(from: ViewportCamera, anchor: SIMD3<Float>)
        case ignored
    }

    private struct Inertia {
        var motion: ViewportInertia
        var kind: Kind
        enum Kind { case orbit(pivot: SIMD3<Float>?), pan(depth: Float) }
    }

    private static let emptyHome = ViewportCamera(target: .zero, distance: 100)

    // MARK: Setting the camera

    /// Shows `camera` (`nil`: the home view), animated or not. Ignored while a transition animates.
    public func setCamera(_ camera: ViewportCamera?, animated: Bool = false) {
        guard animation == nil, camera != self.camera else { return }
        stopInertia()
        if animated && !reduceMotion {
            animate(to: camera, notify: false)
        } else {
            self.camera = camera
            display(camera ?? home)
        }
    }

    /// Back to the home view.
    public func reset(animated: Bool = true) {
        cancelGestures()
        if animated { animate(to: nil, notify: true) } else { commit(nil) }
    }

    /// Turns to one of the standard views, keeping the home view's target and distance.
    public func face(_ view: ViewportCamera.View, animated: Bool = true) {
        if view == .iso { reset(animated: animated); return }
        cancelGestures()
        let target = home.facing(view)
        if animated { animate(to: target, notify: true) } else { commit(target) }
    }

    /// Moves the camera, keeping its angles, to show `bounds` whole in the uncovered part of the view.
    public func fit(_ bounds: ViewportBounds, animated: Bool = true) {
        cancelGestures()
        let target = displayedCamera.fitted(to: bounds, in: viewSize, obscured: obscured)
        if animated { animate(to: target, notify: true) } else { commit(target) }
    }

    /// Recomputes the home view (after the renderer's bounds change, say) and shows it if the
    /// camera is at home.
    public func refresh() {
        let bounds = renderer?.bounds
        let fresh = bounds.map { ViewportCamera.home(fitting: $0, focus: renderer?.homeFocus, in: viewSize, obscured: obscured) }
            ?? Self.emptyHome
        guard fresh != home else { return }
        home = fresh
        if camera == nil, animation == nil { display(home) }
    }

    // MARK: One-pointer drags

    /// A drag was recognized. `start` is where the finger, Pencil, or pointer came down, which
    /// decides what the drag grabs; `location` is where it is now.
    ///
    /// - Returns: Whether the drag does anything (a long press on empty space doesn't).
    @discardableResult
    public func dragBegan(_ source: DragSource, at start: CGPoint, location: CGPoint,
                          modifiers: KeyPress.Modifiers = []) -> Bool {
        drags[source] = nil
        let drag = beginDrag(source, at: start, location: location, modifiers: modifiers)
        drags[source] = drag
        if case .ignored = drag { return false }
        return true
    }

    private func beginDrag(_ source: DragSource, at start: CGPoint, location: CGPoint,
                           modifiers: KeyPress.Modifiers) -> Drag {
        if source == .secondaryButton {
            guard !cameraGestureActive else { return .ignored }
            stopMotion()
            let depth = surfacePoint(under: start).map(displayedCamera.depth(of:)) ?? displayedCamera.distance
            return .pan(anchor: location, from: displayedCamera, depth: depth)
        }
        let forcesOrbit = source == .primaryButton && modifiers.contains(.option)
        let picksUp = source == .pencil || source == .longPress
        if !forcesOrbit, !contentDragActive, let content, let grab = content.grab(start, picksUp, displayedCamera, viewSize) {
            stopMotion()
            grab(start, source == .pencil ? .fine : .standard)
            if location != start { content.continueDrag(location, true) }
            return .content
        }
        if source == .longPress || cameraGestureActive { return .ignored }
        stopMotion()
        return .orbit(anchor: location, from: displayedCamera, pivot: surfacePoint(under: start))
    }

    /// The drag moved; `snapping` is false while ⇧ is held.
    public func dragChanged(_ source: DragSource, to location: CGPoint, snapping: Bool = true) {
        switch drags[source] {
        case .content?:
            content?.continueDrag(location, snapping)
        case .orbit(let anchor, let from, let pivot)?:
            commit(orbited(from, by: CGSize(width: location.x - anchor.x, height: location.y - anchor.y), pivot: pivot))
        case .pan(let anchor, let from, let depth)?:
            var camera = from
            camera.pan(by: CGSize(width: location.x - anchor.x, height: location.y - anchor.y),
                       viewHeight: viewSize.height, atDepth: depth)
            commit(camera)
        case .ignored?, nil:
            break
        }
    }

    /// The drag ended, or was cancelled (content goes back where it was). `velocity`, in points
    /// per second, lets an orbit or a pan coast to a stop.
    public func dragEnded(_ source: DragSource, velocity: CGSize = .zero, cancelled: Bool = false) {
        switch drags[source] {
        case .content?:
            if cancelled { content?.cancelDrag() } else { content?.endDrag() }
        case .orbit(_, _, let pivot)? where !cancelled:
            coast(velocity, .orbit(pivot: pivot))
        case .pan(_, _, let depth)? where !cancelled:
            coast(velocity, .pan(depth: depth))
        default:
            break
        }
        drags[source] = nil
    }

    private func orbited(_ camera: ViewportCamera, by translation: CGSize, pivot: SIMD3<Float>?) -> ViewportCamera {
        var camera = camera
        if let pivot { camera.orbit(by: translation, around: pivot) } else { camera.orbit(by: translation) }
        return camera
    }

    // MARK: Two fingers and trackpads

    /// Two fingers came down and moved, pinched, or twisted (or a trackpad pinch began), with
    /// their center at `centroid`.
    ///
    /// - Returns: Whether the gesture moves the camera; it doesn't while a finger drags content.
    @discardableResult
    public func pinchBegan(at centroid: CGPoint) -> Bool {
        let fingerOnContent = drags.contains { source, drag in
            if case .content = drag { return source != .pencil }
            return false
        }
        if fingerOnContent {
            pinch = .ignored
            return false
        }
        for (source, drag) in drags {
            switch drag {
            case .orbit, .pan: drags[source] = .ignored
            default: break
            }
        }
        stopMotion()
        let camera = displayedCamera
        let anchor = surfacePoint(under: centroid) ?? camera.point(under: centroid, atDepth: camera.distance, in: viewSize)
        pinch = .camera(from: camera, anchor: anchor)
        return true
    }

    /// The fingers' total scale, translation of their center, and rotation (radians, clockwise
    /// positive) since ``pinchBegan(at:)``.
    public func pinchChanged(scale: CGFloat, translation: CGSize, rotation: CGFloat = 0) {
        guard case .camera(let from, let anchor)? = pinch else { return }
        var camera = from
        camera.zoom(by: Float(scale), toward: anchor, limits: distanceLimits)
        if allowsRoll, rotation != 0 { camera.roll(by: Float(rotation)) }
        camera.pan(by: translation, viewHeight: viewSize.height, atDepth: camera.depth(of: anchor))
        commit(camera)
    }

    public func pinchEnded() { pinch = nil }

    /// A trackpad two-finger scroll of `delta` points: pans.
    public func scroll(by delta: CGSize) {
        guard !cameraGestureActive else { return }
        stopMotion()
        var camera = displayedCamera
        camera.pan(by: delta, viewHeight: viewSize.height)
        commit(camera)
    }

    /// Zooms by whole steps of 1.15× (positive: closer), toward `point` (the pointer) when given:
    /// a wheel notch, ⌘+, or ⌘−.
    public func zoom(steps: Float, toward point: CGPoint? = nil) {
        guard steps != 0, !cameraGestureActive else { return }
        stopMotion()
        var camera = displayedCamera
        let factor = pow(ViewportCamera.zoomStep, steps)
        if let point {
            let anchor = surfacePoint(under: point) ?? camera.point(under: point, atDepth: camera.distance, in: viewSize)
            camera.zoom(by: factor, toward: anchor, limits: distanceLimits)
        } else {
            camera.zoom(by: factor, limits: distanceLimits)
        }
        commit(camera)
    }

    // MARK: Taps and hover

    /// A one-finger tap or a click.
    public func tap(at point: CGPoint) { content?.tap(point) }

    /// A double tap or double click: fits the object under it, or goes home on empty space.
    public func doubleTap(at point: CGPoint) {
        if let content, let bounds = content.boundsUnder(point, displayedCamera, viewSize) {
            fit(bounds)
        } else {
            reset()
        }
    }

    /// A tap with several fingers: two undo, three redo (when ``undoTapsEnabled``).
    public func multiFingerTap(touches: Int) {
        guard undoTapsEnabled else { return }
        switch touches {
        case 2: content?.undo()
        case 3: content?.redo()
        default: break
        }
    }

    /// A Pencil (or pointer) hovering at `point`, or leaving (`nil`): the content shows what a
    /// drag starting there would grab.
    public func hover(at point: CGPoint?, source: DragSource = .pencil) {
        guard let content else { return }
        content.hover(point, source == .pencil || source == .longPress, displayedCamera, viewSize)
    }

    /// A double tap or squeeze on Apple Pencil.
    public func pencilAction() { content?.pencilAction() }

    // MARK: Keys

    /// Handles a key: ⌥ arrows orbit, ⇧ arrows pan, ⌘+ and ⌘− zoom, ⌘0 goes home; plain
    /// arrows go to `app` first (to nudge a selection, say) and orbit if it doesn't use them.
    /// Other keys go to `app`.
    ///
    /// - Returns: Whether the viewport or the app used the key.
    @discardableResult
    public func keyPressed(_ press: KeyPress, app: (@MainActor (KeyPress) -> Bool)? = nil) -> Bool {
        if press.modifiers.contains(.command) {
            switch press.key {
            case .character("="), .character("+"): zoom(steps: 1)
            case .character("-"): zoom(steps: -1)
            case .character("0"): reset()
            default: return app?(press) ?? false
            }
            return true
        }
        let direction: CGSize
        switch press.key {
        case .upArrow: direction = CGSize(width: 0, height: -1)
        case .downArrow: direction = CGSize(width: 0, height: 1)
        case .leftArrow: direction = CGSize(width: -1, height: 0)
        case .rightArrow: direction = CGSize(width: 1, height: 0)
        default: return app?(press) ?? false
        }
        var camera = displayedCamera
        if press.modifiers.contains(.shift) {
            let points = CGFloat(camera.distance * ViewportCamera.panStep
                / camera.worldPerPoint(atDepth: camera.distance, viewHeight: viewSize.height))
            camera.pan(by: CGSize(width: direction.width * points, height: direction.height * points), viewHeight: viewSize.height)
        } else if press.modifiers.contains(.option) || !(app?(press) ?? false) {
            camera.orbit(yaw: -Float(direction.width) * ViewportCamera.orbitStep,
                         pitch: Float(direction.height) * ViewportCamera.orbitStep)
        } else {
            return true
        }
        stopMotion()
        commit(camera)
        return true
    }

    // MARK: Coasting

    private func coast(_ velocity: CGSize, _ kind: Inertia.Kind) {
        guard !reduceMotion, let motion = ViewportInertia(velocity: velocity) else { return }
        inertia = Inertia(motion: motion, kind: kind)
        guard runsTimers else { return }
        inertiaTask = Task { [weak self] in
            let clock = ContinuousClock()
            var last = clock.now
            while !Task.isCancelled {
                try? await Task.sleep(for: .milliseconds(8))
                let now = clock.now
                let seconds = Double((now - last) / .seconds(1))
                last = now
                guard let self, self.stepInertia(seconds: seconds) else { return }
            }
        }
    }

    /// Advances coasting by `seconds`; returns whether it's still moving.
    @discardableResult
    func stepInertia(seconds: Double) -> Bool {
        guard var current = inertia else { return false }
        guard let step = current.motion.advance(seconds: seconds) else {
            inertia = nil
            return false
        }
        inertia = current
        var camera = displayedCamera
        switch current.kind {
        case .orbit(let pivot): camera = orbited(camera, by: step, pivot: pivot)
        case .pan(let depth): camera.pan(by: step, viewHeight: viewSize.height, atDepth: depth)
        }
        commit(camera)
        return true
    }

    private func stopInertia() {
        inertia = nil
        inertiaTask?.cancel()
        inertiaTask = nil
    }

    // MARK: Showing

    private var cameraGestureActive: Bool {
        if case .camera? = pinch { return true }
        return drags.values.contains { drag in
            switch drag {
            case .orbit, .pan: true
            default: false
            }
        }
    }

    private var contentDragActive: Bool {
        drags.values.contains { if case .content = $0 { true } else { false } }
    }

    /// The surface under a screen point: the renderer's answer, else the content's object.
    private func surfacePoint(under point: CGPoint) -> SIMD3<Float>? {
        let camera = displayedCamera
        if let surface = renderer?.surfacePoint(under: point, camera: camera, in: viewSize) { return surface }
        if let depth = content?.objectDepth(point, camera, viewSize) {
            return camera.point(under: point, atDepth: depth, in: viewSize)
        }
        return nil
    }

    private func commit(_ camera: ViewportCamera?) {
        self.camera = camera
        display(camera ?? home)
        onChange?(camera)
    }

    private func display(_ camera: ViewportCamera) {
        displayedCamera = camera
        renderer?.draw(from: camera)
        onDisplay?(camera)
    }

    private func cancelGestures() {
        stopInertia()
        for (source, drag) in drags {
            switch drag {
            case .orbit, .pan: drags[source] = .ignored
            default: break
            }
        }
        if pinch != nil { pinch = .ignored }
    }

    private func stopMotion() {
        stopInertia()
        cancelAnimation()
    }

    private func animate(to target: ViewportCamera?, notify: Bool) {
        cancelAnimation()
        let from = displayedCamera
        let to = target ?? home
        guard !reduceMotion, runsTimers, from != to else {
            if notify { commit(target) } else { camera = target; display(to) }
            return
        }
        animation = Task { [weak self] in
            let clock = ContinuousClock()
            let start = clock.now
            while !Task.isCancelled {
                let t = Float(min((clock.now - start) / ViewportCamera.animationDuration, 1))
                guard let self else { return }
                self.display(from.interpolated(to: target ?? self.home, t: t * t * (3 - 2 * t)))
                if t >= 1 { break }
                try? await Task.sleep(for: .milliseconds(8))
            }
            guard let self, !Task.isCancelled else { return }
            self.animation = nil
            if notify { self.commit(target) } else { self.camera = target; self.display(target ?? self.home) }
        }
    }

    private func cancelAnimation() {
        animation?.cancel()
        animation = nil
    }
}

/// A flick's motion after the finger lifts: the velocity decays the way UIKit's scroll views
/// decelerate (×0.998 a millisecond) until it drops below 20 points a second.
public struct ViewportInertia: Hashable, Sendable {
    /// Points per second.
    public private(set) var velocity: CGSize

    /// Points per second below which a flick doesn't coast.
    public static let minimumVelocity: CGFloat = 100
    /// Points per second at which coasting stops.
    public static let stopVelocity: CGFloat = 20
    /// The velocity kept per millisecond.
    public static let decelerationRate: Double = 0.998

    /// Starts coasting at `velocity`; nil when the flick is too slow to coast.
    public init?(velocity: CGSize) {
        guard (velocity.width * velocity.width + velocity.height * velocity.height).squareRoot() >= Self.minimumVelocity
        else { return nil }
        self.velocity = velocity
    }

    /// The translation over the next `seconds`, or nil once the motion has stopped.
    public mutating func advance(seconds: Double) -> CGSize? {
        let speed = (velocity.width * velocity.width + velocity.height * velocity.height).squareRoot()
        guard speed >= Self.stopVelocity, seconds > 0 else { return nil }
        // The exact distance under exponential decay over the interval.
        let k = -log(Self.decelerationRate) * 1_000
        let kept = exp(-k * seconds)
        let travelled = CGFloat((1 - kept) / k)
        let step = CGSize(width: velocity.width * travelled, height: velocity.height * travelled)
        velocity = CGSize(width: velocity.width * CGFloat(kept), height: velocity.height * CGFloat(kept))
        return step
    }
}

/// A ``ViewportManipulating`` value with its types erased, held weakly.
@MainActor
private struct ErasedContent {
    /// What a drag starting at a point grabs: a function that starts the drag, or nil to orbit.
    let grab: (CGPoint, Bool, ViewportCamera, CGSize) -> ((CGPoint, ViewportDragPrecision) -> Void)?
    let objectDepth: (CGPoint, ViewportCamera, CGSize) -> Float?
    let boundsUnder: (CGPoint, ViewportCamera, CGSize) -> ViewportBounds?
    let hover: (CGPoint?, Bool, ViewportCamera, CGSize) -> Void
    let continueDrag: (CGPoint, Bool) -> Void
    let endDrag: () -> Void
    let cancelDrag: () -> Void
    let tap: (CGPoint) -> Void
    let undo: () -> Void
    let redo: () -> Void
    let pencilAction: () -> Void

    init<Content: ViewportManipulating>(_ content: Content) {
        grab = { [weak content] point, picksUp, camera, size in
            guard let content else { return nil }
            let target = ViewportDragTarget(content.hitTest(point, camera: camera, in: size), picksUp: picksUp)
            if case .camera = target { return nil }
            return { [weak content] at, precision in content?.beginDrag(target, at: at, precision: precision) }
        }
        objectDepth = { [weak content] point, camera, size in content?.hitTest(point, camera: camera, in: size).object?.depth }
        boundsUnder = { [weak content] point, camera, size in
            guard let content, let object = content.hitTest(point, camera: camera, in: size).object?.object else { return nil }
            return content.bounds(of: object)
        }
        hover = { [weak content] point, picksUp, camera, size in
            guard let content else { return }
            guard let point else { content.hover(nil); return }
            let target = ViewportDragTarget(content.hitTest(point, camera: camera, in: size), picksUp: picksUp)
            if case .camera = target { content.hover(nil) } else { content.hover(target) }
        }
        continueDrag = { [weak content] in content?.continueDrag(to: $0, snapping: $1) }
        endDrag = { [weak content] in content?.endDrag() }
        cancelDrag = { [weak content] in content?.cancelDrag() }
        tap = { [weak content] in content?.tap(at: $0) }
        undo = { [weak content] in content?.undo() }
        redo = { [weak content] in content?.redo() }
        pencilAction = { [weak content] in content?.pencilAction() }
    }
}
