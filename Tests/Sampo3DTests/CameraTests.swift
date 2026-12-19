// SPDX-License-Identifier: MPL-2.0
import Foundation
#if canImport(CoreGraphics)
import CoreGraphics
#endif
import Testing
@testable import Sampo3D

func close(_ a: Float, _ b: Float, _ tolerance: Float = 1e-3) -> Bool { abs(a - b) < tolerance }
func close(_ a: SIMD3<Float>, _ b: SIMD3<Float>, _ tolerance: Float = 1e-3) -> Bool { length(a - b) < tolerance }
func close(_ a: CGFloat, _ b: CGFloat, _ tolerance: CGFloat = 0.5) -> Bool { abs(a - b) < tolerance }
func close(_ a: CGPoint, _ b: CGPoint, _ tolerance: CGFloat = 0.5) -> Bool { close(a.x, b.x, tolerance) && close(a.y, b.y, tolerance) }

let viewSize = CGSize(width: 800, height: 600)
/// An Ender-3-sized build volume.
let volume = ViewportBounds(min: SIMD3(0, 0, 0), max: SIMD3(235, 235, 250))

func corners(_ box: ViewportBounds) -> [SIMD3<Float>] {
    var result: [SIMD3<Float>] = []
    for x in [box.min.x, box.max.x] { for y in [box.min.y, box.max.y] { for z in [box.min.z, box.max.z] {
        result.append(SIMD3(x, y, z))
    } } }
    return result
}

@Suite("Camera")
struct CameraTests {
    @Test("Z up, yaw 0 looks from the front, level unless rolled")
    func conventions() {
        let front = ViewportCamera(target: .zero, yaw: 0, pitch: 0, distance: 100)
        #expect(close(front.position, SIMD3(0, -100, 0)))
        #expect(close(front.right, SIMD3(1, 0, 0)))
        #expect(close(front.up, SIMD3(0, 0, 1)))
        #expect(close(ViewportCamera(target: .zero, yaw: .pi / 2, pitch: 0, distance: 100).position, SIMD3(100, 0, 0)))
        let above = ViewportCamera(target: .zero, distance: 100)
        #expect(above.position.z > 0 && above.position.y < 0)
        #expect(close(ViewportCamera.defaultFieldOfView, 40 * .pi / 180))
        for yaw in stride(from: Float(-3), through: 3, by: 0.5) {
            #expect(close(ViewportCamera(target: .zero, yaw: yaw, pitch: 0.7, distance: 50).right.z, 0))
        }
    }

    @Test("Home fits the whole box with a margin, from the front, 30° up", arguments: [0.5, 4.0 / 3, 2.2])
    func homeFitsTheBox(aspect: Double) {
        let size = CGSize(width: 600 * aspect, height: 600)
        let camera = ViewportCamera.home(fitting: volume, in: size)
        #expect(camera.yaw == 0 && close(camera.pitch, 30 * .pi / 180))
        #expect(close(camera.target, volume.center))
        for corner in corners(volume) {
            let point = camera.project(corner, in: size)!.point
            #expect(point.x > 0 && point.x < size.width && point.y > 0 && point.y < size.height)
        }
    }

    @Test("Home fits the visible part of the view, above a bottom sheet, looking at the focus")
    func homeFitsTheVisibleArea() {
        let phone = CGSize(width: 402, height: 874)
        let sheet = ViewportInsets(bottom: 520)
        let focus = SIMD3<Float>(117.5, 117.5, 62.5)
        let camera = ViewportCamera.home(fitting: volume, focus: focus, in: phone, obscured: sheet)
        for corner in corners(volume) {
            let point = camera.project(corner, in: phone)!.point
            #expect(point.x > 0 && point.x < phone.width && point.y > 0 && point.y < phone.height - sheet.bottom)
        }
        #expect(close(camera.project(focus, in: phone)!.point, CGPoint(x: phone.width / 2, y: (phone.height - sheet.bottom) / 2)))
        #expect(camera.distance > ViewportCamera.home(fitting: volume, focus: focus, in: phone).distance)
    }

    @Test("Projecting and casting a ray agree, rolled or not")
    func projectAndRay() {
        var camera = ViewportCamera.home(fitting: volume, in: viewSize)
        camera.orbit(by: CGSize(width: 37, height: -12))
        for roll: Float in [0, 0.4] {
            camera.roll = roll
            let world = SIMD3<Float>(50, 80, 20)
            let screen = camera.project(world, in: viewSize)!
            let ray = camera.ray(through: screen.point, in: viewSize)
            #expect(close(ray.point(at: dot(world - ray.origin, ray.direction)), world, 1e-2))
            #expect(close(camera.point(under: screen.point, atDepth: screen.depth, in: viewSize), world, 1e-2))
        }
        #expect(camera.project(camera.position - camera.forward, in: viewSize) == nil, "behind the camera")
    }

    @Test("Orbiting: the model follows the finger, 0.4° a point; pitch clamps")
    func orbit() {
        var camera = ViewportCamera(target: .zero, yaw: 0, pitch: 0.3, distance: 100)
        camera.orbit(by: CGSize(width: 10, height: 0))
        #expect(close(camera.yaw, -10 * 0.4 * .pi / 180), "dragging right turns the model right")
        camera.orbit(by: CGSize(width: 0, height: 10))
        #expect(camera.pitch > 0.3, "dragging down raises the camera")
        camera.orbit(by: CGSize(width: 0, height: 100_000))
        #expect(camera.pitch == ViewportCamera.pitchRange.upperBound)
        camera.orbit(by: CGSize(width: 0, height: -100_000))
        #expect(camera.pitch == ViewportCamera.pitchRange.lowerBound)
    }

    @Test("Orbiting around the point under the finger keeps it still in the world and at its distance")
    func orbitAroundPivot() {
        var camera = ViewportCamera(target: SIMD3(100, 100, 0), yaw: 0.2, pitch: 0.4, distance: 300)
        let pivot = SIMD3<Float>(140, 90, 20)
        let before = length(camera.position - pivot)
        let reference = camera
        camera.orbit(by: CGSize(width: 60, height: -25), around: pivot)
        #expect(close(length(camera.position - pivot), before, 1e-2))
        var plain = reference
        plain.orbit(by: CGSize(width: 60, height: -25))
        #expect(close(camera.yaw, plain.yaw) && close(camera.pitch, plain.pitch), "the same angles as orbiting the target")
        var centered = reference
        centered.orbit(by: CGSize(width: 60, height: -25), around: reference.target)
        #expect(close(centered.target, reference.target, 1e-3), "about the target, the target stays")
        let clamped = { () -> ViewportCamera in
            var c = reference
            c.orbit(by: CGSize(width: 0, height: 100_000), around: pivot)
            return c
        }()
        #expect(clamped.pitch == ViewportCamera.pitchRange.upperBound)
        #expect(close(length(clamped.position - pivot), before, 1e-1))
    }

    @Test("Panning keeps the point under the fingers under them, at its depth")
    func pan() {
        var camera = ViewportCamera(target: SIMD3(50, 50, 10), yaw: 0.4, pitch: 0.5, distance: 120)
        let near = SIMD3<Float>(50, 30, 30)
        let depth = camera.depth(of: near)
        let before = camera.project(near, in: viewSize)!.point
        camera.pan(by: CGSize(width: 40, height: 25), viewHeight: viewSize.height, atDepth: depth)
        let after = camera.project(near, in: viewSize)!.point
        #expect(close(after.x - before.x, 40) && close(after.y - before.y, 25))
    }

    @Test("Zoom dollies within 20 mm (or a quarter of home) and four times home, toward the fingers")
    func zoom() {
        var camera = ViewportCamera(target: .zero, distance: 100)
        let limits = ViewportCamera.distanceLimits(home: 400)
        camera.zoom(by: 2, limits: limits)
        #expect(camera.distance == 50)
        camera.zoom(by: 1_000, limits: limits)
        #expect(camera.distance == 20)
        camera.zoom(by: 0.0001, limits: limits)
        #expect(camera.distance == 1_600)
        #expect(ViewportCamera.distanceLimits(home: 40).lowerBound == 10)
        camera.zoom(by: .nan, limits: 1...10_000)
        #expect(camera.distance == 1_600)

        var toward = ViewportCamera(target: SIMD3(100, 100, 0), yaw: 0.3, pitch: 0.5, distance: 400)
        let finger = CGPoint(x: 600, y: 200)
        let anchor = toward.point(under: finger, atDepth: 350, in: viewSize)
        toward.zoom(by: 2.5, toward: anchor, limits: 1...10_000)
        #expect(close(toward.distance, 160))
        #expect(close(toward.project(anchor, in: viewSize)!.point, finger), "the point under the fingers stays put")
        toward.zoom(by: 1_000, toward: anchor, limits: 20...10_000)
        #expect(close(toward.distance, 20) && close(toward.project(anchor, in: viewSize)!.point, finger))
    }

    @Test("A positive roll turns the picture clockwise")
    func roll() {
        var camera = ViewportCamera(target: .zero, yaw: 0, pitch: 0, distance: 100)
        let rightOfCenter = SIMD3<Float>(20, 0, 0)
        let before = camera.project(rightOfCenter, in: viewSize)!.point
        camera.roll(by: 0.3)
        let after = camera.project(rightOfCenter, in: viewSize)!.point
        #expect(after.y > before.y, "a point right of center moves down")
        #expect(camera.facing(.top).roll == 0)
    }

    @Test("Standard views, the nearest one, and turning the short way")
    func viewsAndInterpolation() {
        let camera = ViewportCamera(target: .zero, distance: 100)
        #expect(camera.facing(.top).position.z > 99)
        #expect(camera.facing(.bottom).position.z < -99)
        #expect(camera.facing(.rear).position.y > 99)
        #expect(camera.facing(.front).position.y < -99)
        #expect(camera.facing(.left).position.x < -99)
        #expect(camera.facing(.right).position.x > 99)
        for view in ViewportCamera.View.allCases { #expect(camera.facing(view).nearestView == view) }
        let halfway = ViewportCamera(target: .zero, yaw: 3, distance: 100)
            .interpolated(to: ViewportCamera(target: .zero, yaw: -3, distance: 200), t: 0.5)
        #expect(abs(halfway.yaw) > 3, "through ±π, not through 0")
        #expect(close(halfway.distance, 100 * Float(2).squareRoot(), 0.01))
    }

    @Test("The camera saves and restores; older saves without roll still load")
    func codable() throws {
        var camera = ViewportCamera.home(fitting: volume, in: viewSize)
        camera.orbit(by: CGSize(width: 12, height: 34))
        let data = try JSONEncoder().encode(camera)
        #expect(try JSONDecoder().decode(ViewportCamera.self, from: data) == camera)
        let old = #"{"target":[1,2,3],"yaw":0.5,"pitch":0.25,"distance":300}"#
        let decoded = try JSONDecoder().decode(ViewportCamera.self, from: Data(old.utf8))
        #expect(decoded.roll == 0 && decoded.verticalFieldOfView == ViewportCamera.defaultFieldOfView)
    }

    @Test("Bounds from points, and rays through boxes")
    func boundsAndRays() {
        let box = ViewportBounds([SIMD3(1, 5, -2), SIMD3(-3, 2, 4)])!
        #expect(box.min == SIMD3(-3, 2, -2) && box.max == SIMD3(1, 5, 4))
        #expect(ViewportBounds([SIMD3<Float>]()) == nil)
        let ray = ViewportRay(origin: SIMD3(0, -10, 0), direction: SIMD3(0, 1, 0))
        #expect(ray.intersection(with: ViewportBounds(min: SIMD3(-1, -1, -1), max: SIMD3(1, 1, 1))) == 9)
        #expect(ray.intersection(with: ViewportBounds(min: SIMD3(5, -1, -1), max: SIMD3(6, 1, 1))) == nil)
    }

    @Test("Coasting decays like UIKit's scroll views and stops")
    func inertia() {
        #expect(ViewportInertia(velocity: CGSize(width: 50, height: 0)) == nil, "too slow to coast")
        var motion = ViewportInertia(velocity: CGSize(width: 1_000, height: 0))!
        var travelled: CGFloat = 0
        var steps = 0
        while let step = motion.advance(seconds: 1.0 / 120) {
            travelled += step.width
            steps += 1
        }
        // ∫ v₀·0.998^(1000t) dt to the stop velocity: (1000 − 20) / (−ln 0.998 · 1000) ≈ 489.5 points.
        #expect(close(travelled, 489.5, 1))
        #expect(steps > 100 && steps < 300)
    }
}
