// SPDX-License-Identifier: MPL-2.0
import Foundation
#if canImport(CoreGraphics)
import CoreGraphics
#endif

/// What is under a point of a viewport, as the renderer sees it: the nearest handle within its
/// touch target and the nearest object, each with its depth.
///
/// The renderer only reports; ``ViewportDragTarget/init(_:picksUp:)`` decides what a drag
/// grabs, so every renderer follows the same rules.
public struct ViewportHit<Handle: Hashable & Sendable, Object: Hashable & Sendable>: Hashable, Sendable {
    /// A handle (a gizmo's arrow, ring, or knob) near the point.
    public struct HandleHit: Hashable, Sendable {
        public var handle: Handle
        /// Whether the point is on the handle's drawn shape, not only inside its larger touch target.
        public var isOnShape: Bool
        /// Millimeters from the camera along the viewing direction.
        public var depth: Float
        public init(_ handle: Handle, isOnShape: Bool, depth: Float) {
            self.handle = handle
            self.isOnShape = isOnShape
            self.depth = depth
        }
    }

    /// An object whose surface is under the point.
    public struct ObjectHit: Hashable, Sendable {
        public var object: Object
        /// Whether it's selected: a finger drags a selected object and orbits over others.
        public var isSelected: Bool
        /// Millimeters from the camera along the viewing direction, to the surface under the point.
        public var depth: Float
        /// Whether drags may move it; a read-only view reports objects (for orbiting about them
        /// and fitting them) without letting them be grabbed.
        public var isMovable: Bool
        public init(_ object: Object, isSelected: Bool, depth: Float, isMovable: Bool = true) {
            self.object = object
            self.isSelected = isSelected
            self.depth = depth
            self.isMovable = isMovable
        }
    }

    public var handle: HandleHit?
    public var object: ObjectHit?

    public init(handle: HandleHit? = nil, object: ObjectHit? = nil) {
        self.handle = handle
        self.object = object
    }

    /// Empty space.
    public static var nothing: ViewportHit { ViewportHit() }
}

/// What a one-finger drag (or a Pencil, primary-button, or long-press drag) grabs.
public enum ViewportDragTarget<Handle: Hashable & Sendable, Object: Hashable & Sendable>: Hashable, Sendable {
    case handle(Handle)
    case object(Object)
    /// Nothing to grab: the drag orbits the camera.
    case camera

    /// Decides what a drag starting on `hit` grabs (docs/spec.md, "What a drag grabs").
    ///
    /// Handles have touch targets larger than they look, which on a small object would cover
    /// it. So: a point on a handle's drawn shape grabs the handle when that part is in front
    /// of the object under the point; a point on the selected object grabs the object (with
    /// `picksUp`, a long press or the Pencil, any object); otherwise the nearest handle within
    /// reach; otherwise the drag orbits. Objects that aren't movable are never grabbed.
    public init(_ hit: ViewportHit<Handle, Object>, picksUp: Bool) {
        let objectDepth = hit.object?.depth ?? .infinity
        if let handle = hit.handle, handle.isOnShape, handle.depth < objectDepth {
            self = .handle(handle.handle)
        } else if let object = hit.object, object.isMovable, object.isSelected || picksUp {
            self = .object(object.object)
        } else if let handle = hit.handle {
            self = .handle(handle.handle)
        } else {
            self = .camera
        }
    }
}

/// How finely a drag snaps: the Pencil drags with finer steps than a finger.
public enum ViewportDragPrecision: Hashable, Sendable {
    case standard
    case fine
}

/// Something in a viewport that answers "what is under this point?": a renderer, or the model
/// behind it.
@MainActor
public protocol ViewportHitTesting: AnyObject {
    associatedtype Handle: Hashable & Sendable
    associatedtype Object: Hashable & Sendable

    /// The handle and object under `point`, in a view of `size` points seen from `camera`.
    func hitTest(_ point: CGPoint, camera: ViewportCamera, in size: CGSize) -> ViewportHit<Handle, Object>

    /// An object's bounds, for fitting it into view on a double tap; nil to go home instead.
    func bounds(of object: Object) -> ViewportBounds?
}

extension ViewportHitTesting {
    public func bounds(of object: Object) -> ViewportBounds? { nil }
}

/// Content whose objects and handles can be dragged, tapped, and undone in a viewport.
///
/// ``ViewportInput`` calls these as gestures happen, after it has decided that a gesture is
/// meant for the content rather than the camera. Points are the view's, origin top-left.
@MainActor
public protocol ViewportManipulating: ViewportHitTesting {
    /// A drag grabbed a handle or an object (never ``ViewportDragTarget/camera``).
    func beginDrag(_ target: ViewportDragTarget<Handle, Object>, at point: CGPoint, precision: ViewportDragPrecision)
    /// The drag moved; `snapping` is false while ⇧ is held.
    func continueDrag(to point: CGPoint, snapping: Bool)
    /// The drag ended: keep the change (and record it for undo).
    func endDrag()
    /// The drag was cancelled: put things back.
    func cancelDrag()
    /// A one-finger tap or a click (select what's under it).
    func tap(at point: CGPoint)
    /// What a Pencil hovering over the screen (or a pointer) would grab; nil when nothing.
    func hover(_ target: ViewportDragTarget<Handle, Object>?)
    /// A two-finger tap, when ``ViewportInput/undoTapsEnabled`` is on.
    func undo()
    /// A three-finger tap, when ``ViewportInput/undoTapsEnabled`` is on.
    func redo()
    /// A double tap or squeeze on Apple Pencil (cycle tools, say).
    func pencilAction()
}

extension ViewportManipulating {
    public func cancelDrag() { endDrag() }
    public func tap(at point: CGPoint) {}
    public func hover(_ target: ViewportDragTarget<Handle, Object>?) {}
    public func undo() {}
    public func redo() {}
    public func pencilAction() {}
}

/// Something that draws a viewport's scene: a Metal renderer for toolpaths, a RealityKit scene
/// for meshes.
///
/// The viewport asks it what the home view should frame and tells it, for every change
/// (gesture frames included), where to draw from.
@MainActor
public protocol ViewportRenderer: AnyObject {
    /// What the home view frames; nil while there is nothing to show.
    var bounds: ViewportBounds? { get }
    /// The point the home view looks at; nil for the center of ``bounds``.
    var homeFocus: SIMD3<Float>? { get }
    /// Draws the scene from `camera`, now or on the next display frame.
    func draw(from camera: ViewportCamera)
    /// The surface point under a screen point, if the renderer can tell: orbiting turns about
    /// it and zooming heads for it. Nil falls back to the content's hit test, then the target's depth.
    func surfacePoint(under point: CGPoint, camera: ViewportCamera, in size: CGSize) -> SIMD3<Float>?
}

extension ViewportRenderer {
    public var homeFocus: SIMD3<Float>? { nil }
    public func surfacePoint(under point: CGPoint, camera: ViewportCamera, in size: CGSize) -> SIMD3<Float>? { nil }
}
