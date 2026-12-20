// SPDX-License-Identifier: MPL-2.0
import Foundation
#if canImport(CoreGraphics)
import CoreGraphics
#endif

/// Where a 3D view looks from: a turntable camera that orbits a target point.
///
/// Coordinates are a fabrication world's, in millimeters with Z up: for a printer, the origin
/// at the bed's front-left corner, +X to the right, +Y toward the back. `yaw` 0 puts the camera
/// in front looking toward +Y, and `pitch` is the angle above the XY plane. The camera only
/// rolls when an app turns twisting on (``ViewportInput/allowsRoll``).
///
/// The camera is a value: save it (it's `Codable`), hand it from one view to another, or bind
/// it to a ``ViewportInput`` that moves it with gestures. Screen points are a view's, with the
/// origin at the top-left corner and y growing downward, as in SwiftUI and UIKit.
public struct ViewportCamera: Hashable, Codable, Sendable {
    /// The point the camera looks at, in millimeters.
    public var target: SIMD3<Float>
    /// Rotation about +Z in radians; 0 looks from the front (−Y), π/2 from the right (+X).
    public var yaw: Float
    /// Angle above the XY plane in radians, within ``pitchRange``.
    public var pitch: Float
    /// Distance from the target in millimeters.
    public var distance: Float
    /// Vertical field of view in radians.
    public var verticalFieldOfView: Float
    /// Rotation about the viewing direction in radians; positive turns the picture clockwise.
    public var roll: Float

    /// Creates a camera; `pitch` is clamped to ``pitchRange``.
    public init(target: SIMD3<Float>, yaw: Float = 0, pitch: Float = Self.defaultPitch, distance: Float,
                verticalFieldOfView: Float = Self.defaultFieldOfView, roll: Float = 0) {
        self.target = target
        self.yaw = yaw
        self.pitch = min(max(pitch, Self.pitchRange.lowerBound), Self.pitchRange.upperBound)
        self.distance = distance
        self.verticalFieldOfView = verticalFieldOfView
        self.roll = roll
    }

    private enum CodingKeys: String, CodingKey { case target, yaw, pitch, distance, verticalFieldOfView, roll }

    public init(from decoder: any Decoder) throws {
        let values = try decoder.container(keyedBy: CodingKeys.self)
        self.init(target: try values.decode(SIMD3<Float>.self, forKey: .target),
                  yaw: try values.decode(Float.self, forKey: .yaw),
                  pitch: try values.decode(Float.self, forKey: .pitch),
                  distance: try values.decode(Float.self, forKey: .distance),
                  verticalFieldOfView: try values.decodeIfPresent(Float.self, forKey: .verticalFieldOfView)
                      ?? Self.defaultFieldOfView,
                  roll: try values.decodeIfPresent(Float.self, forKey: .roll) ?? 0)
    }

    // MARK: Conventions (docs/spec.md, "Numbers")

    /// 30° above the XY plane: the home view's angle.
    public static let defaultPitch: Float = 30 * .pi / 180
    /// 40°.
    public static let defaultFieldOfView: Float = 40 * .pi / 180
    /// −85° (slightly below) to +89° (top down).
    public static let pitchRange: ClosedRange<Float> = (-85 * .pi / 180)...(89 * .pi / 180)
    /// 0.4° of orbit per point of drag.
    public static let orbitRate: Float = 0.4 * .pi / 180
    /// 15° of orbit per arrow-key press.
    public static let orbitStep: Float = 15 * .pi / 180
    /// 5 % of the distance per arrow-key press.
    public static let panStep: Float = 0.05
    /// 1.15× per wheel notch or key press.
    public static let zoomStep: Float = 1.15
    /// The margin around what the home view frames: 10 %.
    public static let homeMargin: Float = 1.1
    /// How long a reset or a turn to a standard view animates: 0.3 s (none with Reduce Motion).
    public static let animationDuration: Duration = .milliseconds(300)

    // MARK: Frame

    /// Unit vector from the target toward the camera.
    public var backward: SIMD3<Float> {
        let flat = cos(pitch)
        return SIMD3(flat * sin(yaw), -flat * cos(yaw), sin(pitch))
    }

    /// The direction the camera looks (unit length).
    public var forward: SIMD3<Float> { -backward }

    /// The screen's +x direction in the world (unit length; level unless the camera rolls).
    public var right: SIMD3<Float> {
        let level = SIMD3<Float>(cos(yaw), sin(yaw), 0)
        guard roll != 0 else { return level }
        return level * cos(roll) + cross(level, forward) * sin(roll)
    }

    /// The screen's up direction in the world (unit length).
    public var up: SIMD3<Float> { cross(right, forward) }

    /// Where the camera is, in millimeters.
    public var position: SIMD3<Float> { target + backward * distance }

    // MARK: Screen and world

    /// Where a world point lands in a view of `size` points, and its depth in millimeters
    /// along the viewing direction; nil when it's behind the camera.
    public func project(_ point: SIMD3<Float>, in size: CGSize) -> (point: CGPoint, depth: Float)? {
        let v = point - position
        let depth = dot(v, forward)
        guard depth > 1e-6, size.height > 0 else { return nil }
        let f = 1 / tan(verticalFieldOfView / 2)
        let aspect = Float(size.width / size.height)
        let x = dot(v, right) * f / (depth * aspect)
        let y = dot(v, up) * f / depth
        return (CGPoint(x: CGFloat((x + 1) / 2) * size.width, y: CGFloat((1 - y) / 2) * size.height), depth)
    }

    /// The ray from the camera through a point of a view of `size` points.
    public func ray(through point: CGPoint, in size: CGSize) -> ViewportRay {
        let aspect = Float(size.width / max(size.height, 1))
        let t = tan(verticalFieldOfView / 2)
        let x = Float(point.x / max(size.width, 1)) * 2 - 1
        let y = 1 - Float(point.y / max(size.height, 1)) * 2
        return ViewportRay(origin: position, direction: forward + right * (x * t * aspect) + up * (y * t))
    }

    /// The world point under a screen point, `depth` millimeters in front of the camera.
    public func point(under screenPoint: CGPoint, atDepth depth: Float, in size: CGSize) -> SIMD3<Float> {
        let ray = ray(through: screenPoint, in: size)
        return ray.point(at: depth / max(dot(ray.direction, forward), 1e-6))
    }

    /// The depth of a world point along the viewing direction, in millimeters.
    public func depth(of point: SIMD3<Float>) -> Float { dot(point - position, forward) }

    /// Millimeters per screen point at `depth` millimeters in front of the camera, in a view
    /// `viewHeight` points tall.
    public func worldPerPoint(atDepth depth: Float, viewHeight: CGFloat) -> Float {
        2 * depth * tan(verticalFieldOfView / 2) / Float(max(viewHeight, 1))
    }

    // MARK: Moving

    /// Turns the camera about its target for a drag of `translation` points: the model
    /// follows the finger, so dragging right turns it right and dragging down tilts its top
    /// toward the viewer (the camera rises).
    public mutating func orbit(by translation: CGSize) {
        orbit(yaw: -Float(translation.width) * Self.orbitRate, pitch: Float(translation.height) * Self.orbitRate)
    }

    /// Turns the camera about `pivot` (the point under the finger) for a drag of `translation`
    /// points, by the same rule; the pivot stays put in the world.
    public mutating func orbit(by translation: CGSize, around pivot: SIMD3<Float>) {
        orbit(yaw: -Float(translation.width) * Self.orbitRate, pitch: Float(translation.height) * Self.orbitRate,
              around: pivot)
    }

    /// Turns the camera by angles in radians about its target; pitch stays within ``pitchRange``.
    public mutating func orbit(yaw deltaYaw: Float, pitch deltaPitch: Float) {
        yaw = (yaw + deltaYaw).remainder(dividingBy: 2 * .pi)
        pitch = min(max(pitch + deltaPitch, Self.pitchRange.lowerBound), Self.pitchRange.upperBound)
    }

    /// Turns the camera by angles in radians about `pivot`, turntable style: yaw about the
    /// vertical through the pivot, pitch about the level axis through it.
    public mutating func orbit(yaw deltaYaw: Float, pitch deltaPitch: Float, around pivot: SIMD3<Float>) {
        let newPitch = min(max(pitch + deltaPitch, Self.pitchRange.lowerBound), Self.pitchRange.upperBound)
        let level = SIMD3<Float>(cos(yaw), sin(yaw), 0)
        // Raising the camera turns the rig about the level axis the negative way.
        var offset = rotate(target - pivot, about: level, by: -(newPitch - pitch))
        offset = rotate(offset, about: SIMD3(0, 0, 1), by: deltaYaw)
        target = pivot + offset
        yaw = (yaw + deltaYaw).remainder(dividingBy: 2 * .pi)
        pitch = newPitch
    }

    /// Moves the camera so the point under the fingers follows a drag of `translation` points
    /// in a view `viewHeight` points tall; `depth` is that point's depth (the target's if nil).
    public mutating func pan(by translation: CGSize, viewHeight: CGFloat, atDepth depth: Float? = nil) {
        let scale = worldPerPoint(atDepth: depth ?? distance, viewHeight: viewHeight)
        target += (up * Float(translation.height) - right * Float(translation.width)) * scale
    }

    /// Dollies toward the target: a factor above 1 moves closer. The distance stays within `limits`.
    public mutating func zoom(by factor: Float, limits: ClosedRange<Float>) {
        guard factor > 0, factor.isFinite else { return }
        distance = min(max(distance / factor, limits.lowerBound), limits.upperBound)
    }

    /// Dollies toward `anchor` (the point under the fingers or the pointer), which stays where
    /// it is on screen. The distance stays within `limits`.
    public mutating func zoom(by factor: Float, toward anchor: SIMD3<Float>, limits: ClosedRange<Float>) {
        guard factor > 0, factor.isFinite, distance > 0 else { return }
        let applied = distance / min(max(distance / factor, limits.lowerBound), limits.upperBound)
        target = anchor + (target - anchor) / applied
        distance /= applied
    }

    /// Rolls the picture by `angle` radians, clockwise when positive.
    public mutating func roll(by angle: Float) {
        roll = (roll + angle).remainder(dividingBy: 2 * .pi)
    }

    /// The distances the camera may take when its home distance is `home`: from 20 mm (or a
    /// quarter of the home distance, for small things) to four times the home distance.
    public static func distanceLimits(home: Float) -> ClosedRange<Float> {
        let low = min(20, home * 0.25)
        return low...max(home * 4, low)
    }

    /// A camera part way from `self` to `other` (`t` from 0 to 1, linear), turning the short way.
    public func interpolated(to other: ViewportCamera, t: Float) -> ViewportCamera {
        func turn(_ from: Float, _ to: Float) -> Float {
            let value = (to - from).remainder(dividingBy: 2 * .pi)
            return value.isNaN ? 0 : value
        }
        var camera = self
        camera.target = target + (other.target - target) * t
        camera.yaw = yaw + turn(yaw, other.yaw) * t
        camera.pitch = pitch + (other.pitch - pitch) * t
        camera.roll = roll + turn(roll, other.roll) * t
        camera.distance = distance * pow(other.distance / max(distance, 1e-6), t)
        camera.verticalFieldOfView = verticalFieldOfView + (other.verticalFieldOfView - verticalFieldOfView) * t
        return camera
    }

    // MARK: Home, fitting, and standard views

    /// The home view: `bounds` whole from the default angle with a 10 % margin, fitted to the
    /// part of the view that isn't covered (`obscured`, in points from each edge) and centered
    /// in it.
    ///
    /// - Parameters:
    ///   - bounds: What must fit, in millimeters.
    ///   - focus: The point to look at; the center of `bounds` if nil. A printer's plate view
    ///     looks at the bed's center a quarter of the way up its build volume.
    ///   - size: The view's size in points.
    ///   - obscured: Points covered by other interface at each edge (a phone's bottom sheet).
    public static func home(fitting bounds: ViewportBounds, focus: SIMD3<Float>? = nil, in size: CGSize,
                            obscured: ViewportInsets = .zero, yaw: Float = 0, pitch: Float = defaultPitch) -> ViewportCamera {
        ViewportCamera(target: .zero, yaw: yaw, pitch: pitch, distance: 1)
            .fitted(to: bounds, focus: focus, in: size, obscured: obscured)
    }

    /// This camera, keeping its angles, moved to show `bounds` whole with a 10 % margin in the
    /// uncovered part of the view (a double tap on an object fits it this way).
    public func fitted(to bounds: ViewportBounds, focus: SIMD3<Float>? = nil, in size: CGSize,
                       obscured: ViewportInsets = .zero) -> ViewportCamera {
        var camera = self
        camera.target = focus ?? bounds.center
        let height = max(size.height, 1)
        let visible = CGSize(width: max(size.width - obscured.left - obscured.right, 1),
                             height: max(size.height - obscured.top - obscured.bottom, 1))
        let radius = max(length(bounds.size) / 2, 1)
        let tangent = tan(verticalFieldOfView / 2)
        let vertical = atan(tangent * Float(visible.height / height))
        let horizontal = atan(tangent * Float(visible.width / height))
        camera.distance = radius / sin(min(vertical, horizontal)) * Self.homeMargin
        let shift = CGSize(width: (obscured.left - obscured.right) / 2, height: (obscured.top - obscured.bottom) / 2)
        if shift.width != 0 || shift.height != 0 { camera.pan(by: shift, viewHeight: height) }
        return camera
    }

    /// A camera that shows `bounds` whole, centered, from the given angle, in a view of the
    /// given width-to-height ratio.
    public static func fitting(_ bounds: ViewportBounds, aspectRatio: Float, yaw: Float = 0,
                               pitch: Float = defaultPitch) -> ViewportCamera {
        home(fitting: bounds, in: CGSize(width: 1_000 * CGFloat(max(aspectRatio, 1e-3)), height: 1_000), yaw: yaw, pitch: pitch)
    }

    /// The default angle (⌘0 resets to it) and the six standard views.
    public enum View: Int, CaseIterable, Codable, Sendable {
        case iso, top, bottom, front, rear, left, right
    }

    /// This camera turned to face one of the standard views, keeping its target and distance.
    public func facing(_ view: View) -> ViewportCamera {
        var camera = self
        camera.roll = 0
        switch view {
        case .iso: camera.yaw = 0; camera.pitch = Self.defaultPitch
        case .top: camera.yaw = 0; camera.pitch = Self.pitchRange.upperBound
        case .bottom: camera.yaw = 0; camera.pitch = Self.pitchRange.lowerBound
        case .front: camera.yaw = 0; camera.pitch = 0
        case .rear: camera.yaw = .pi; camera.pitch = 0
        case .left: camera.yaw = -.pi / 2; camera.pitch = 0
        case .right: camera.yaw = .pi / 2; camera.pitch = 0
        }
        return camera
    }

    /// The standard view nearest to this camera's angle, for descriptions.
    public var nearestView: View {
        if pitch > 60 * .pi / 180 { return .top }
        if pitch < -60 * .pi / 180 { return .bottom }
        let quarter = (Int((yaw / (.pi / 2)).rounded()) % 4 + 4) % 4
        let side: View = [.front, .right, .rear, .left][quarter]
        return side == .front && pitch > 15 * .pi / 180 ? .iso : side
    }
}

/// An axis-aligned box in millimeters.
public struct ViewportBounds: Hashable, Codable, Sendable {
    public var min: SIMD3<Float>
    public var max: SIMD3<Float>
    public init(min: SIMD3<Float>, max: SIMD3<Float>) { self.min = min; self.max = max }
    public var center: SIMD3<Float> { (min + max) / 2 }
    public var size: SIMD3<Float> { max - min }

    /// The smallest box around `points`; nil when there are none.
    public init?(_ points: some Sequence<SIMD3<Float>>) {
        var low = SIMD3<Float>(repeating: .infinity), high = SIMD3<Float>(repeating: -.infinity)
        var any = false
        for point in points {
            low = pointwiseMin(low, point)
            high = pointwiseMax(high, point)
            any = true
        }
        guard any else { return nil }
        self.init(min: low, max: high)
    }

    /// The box around this one and `other`.
    public func union(_ other: ViewportBounds) -> ViewportBounds {
        ViewportBounds(min: pointwiseMin(min, other.min), max: pointwiseMax(max, other.max))
    }
}

/// A ray in the world, in millimeters.
public struct ViewportRay: Hashable, Sendable {
    public var origin: SIMD3<Float>
    /// Unit length.
    public var direction: SIMD3<Float>

    /// Creates a ray; `direction` is normalized.
    public init(origin: SIMD3<Float>, direction: SIMD3<Float>) {
        self.origin = origin
        self.direction = normalize(direction)
    }

    /// The point `t` millimeters along the ray.
    public func point(at t: Float) -> SIMD3<Float> { origin + direction * t }

    /// How far along the ray it enters `box` (0 when it starts inside), or nil if it misses.
    public func intersection(with box: ViewportBounds) -> Float? {
        var near = -Float.infinity, far = Float.infinity
        for axis in 0..<3 {
            let d = direction[axis], o = origin[axis]
            if abs(d) < 1e-9 {
                if o < box.min[axis] || o > box.max[axis] { return nil }
            } else {
                var a = (box.min[axis] - o) / d, b = (box.max[axis] - o) / d
                if a > b { swap(&a, &b) }
                near = Swift.max(near, a)
                far = Swift.min(far, b)
                if near > far { return nil }
            }
        }
        return far > 0 ? Swift.max(near, 0) : nil
    }
}

/// Points covered by other interface at each edge of a view.
public struct ViewportInsets: Hashable, Codable, Sendable {
    public var top: CGFloat
    public var left: CGFloat
    public var bottom: CGFloat
    public var right: CGFloat
    public init(top: CGFloat = 0, left: CGFloat = 0, bottom: CGFloat = 0, right: CGFloat = 0) {
        self.top = top; self.left = left; self.bottom = bottom; self.right = right
    }
    public static let zero = ViewportInsets()
}

// MARK: Vector helpers (the simd module isn't on Linux)

@inline(__always) func dot(_ a: SIMD3<Float>, _ b: SIMD3<Float>) -> Float { (a * b).sum() }
@inline(__always) func length(_ a: SIMD3<Float>) -> Float { dot(a, a).squareRoot() }
@inline(__always) func normalize(_ a: SIMD3<Float>) -> SIMD3<Float> { a / Swift.max(length(a), 1e-12) }
@inline(__always) func cross(_ a: SIMD3<Float>, _ b: SIMD3<Float>) -> SIMD3<Float> {
    SIMD3(a.y * b.z - a.z * b.y, a.z * b.x - a.x * b.z, a.x * b.y - a.y * b.x)
}
/// Rodrigues' rotation of `v` about the unit `axis` by `angle` radians (right-handed).
@inline(__always) func rotate(_ v: SIMD3<Float>, about axis: SIMD3<Float>, by angle: Float) -> SIMD3<Float> {
    let c = cos(angle), s = sin(angle)
    return v * c + cross(axis, v) * s + axis * dot(axis, v) * (1 - c)
}
