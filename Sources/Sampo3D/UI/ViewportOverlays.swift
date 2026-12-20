// SPDX-License-Identifier: MPL-2.0
#if canImport(SwiftUI)
import SwiftUI

/// The usual overlays: the view cube top trailing, the axes bottom leading, and the scale bar
/// bottom trailing.
public struct ViewportStandardOverlays: View {
    private let viewport: ViewportProxy
    public init(_ viewport: ViewportProxy) { self.viewport = viewport }

    public var body: some View {
        ZStack {
            ViewCube(viewport).frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topTrailing)
            AxisIndicator(viewport).frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .bottomLeading)
            ScaleBar(viewport).frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .bottomTrailing)
        }
        .padding()
    }
}

/// A small cube turned with the camera; tap a face to look from that side.
public struct ViewCube: View {
    private let viewport: ViewportProxy
    @ScaledMetric(relativeTo: .caption) private var size: CGFloat = 72

    public init(_ viewport: ViewportProxy) { self.viewport = viewport }

    private struct Face: Identifiable {
        let view: ViewportCamera.View
        let normal: SIMD3<Float>
        var id: Int { view.rawValue }
    }

    private static let faces = [
        Face(view: .top, normal: SIMD3(0, 0, 1)), Face(view: .bottom, normal: SIMD3(0, 0, -1)),
        Face(view: .front, normal: SIMD3(0, -1, 0)), Face(view: .rear, normal: SIMD3(0, 1, 0)),
        Face(view: .right, normal: SIMD3(1, 0, 0)), Face(view: .left, normal: SIMD3(-1, 0, 0)),
    ]

    public var body: some View {
        let camera = viewport.camera
        let visible = Self.faces
            .map { ($0, dot($0.normal, camera.backward)) }
            .filter { $0.1 > 0.05 }
            .sorted { $0.1 < $1.1 }
        ZStack {
            ForEach(visible, id: \.0.id) { face, facing in
                let corners = Self.corners(face.normal).map { Self.screen($0, camera, size) }
                let shape = Polygon(points: corners)
                Button { viewport.face(face.view) } label: {
                    shape.fill(.regularMaterial)
                        .overlay(shape.stroke(.secondary, lineWidth: 1))
                        .overlay {
                            Text(face.view.localizedName)
                                .font(.caption2.weight(.semibold))
                                .minimumScaleFactor(0.5)
                                .lineLimit(1)
                                .frame(width: size * 0.5)
                                .position(Self.screen(face.normal * 0.5, camera, size))
                                .opacity(Double(min(1, facing * 2)))
                        }
                        .contentShape(shape)
                }
                .buttonStyle(.plain)
                .accessibilityLabel(face.view.localizedName)
            }
        }
        .frame(width: size, height: size)
        .accessibilityElement(children: .contain)
        .accessibilityLabel(Text("View Cube", bundle: .module, comment: "Accessibility label"))
    }

    /// A face's corners on the unit cube, in order around it.
    private static func corners(_ normal: SIMD3<Float>) -> [SIMD3<Float>] {
        let axis = normal.x != 0 ? 0 : normal.y != 0 ? 1 : 2
        let (a, b) = [(1, 2), (0, 2), (0, 1)][axis]
        return [(-1, -1), (1, -1), (1, 1), (-1, 1)].map { u, v in
            var p = normal * 0.5
            p[a] = Float(u) * 0.5
            p[b] = Float(v) * 0.5
            return p
        }
    }

    /// Orthographic projection of a point near the origin into a square of `size` points.
    static func screen(_ p: SIMD3<Float>, _ camera: ViewportCamera, _ size: CGFloat) -> CGPoint {
        let scale = Float(size) * 0.55
        return CGPoint(x: CGFloat(dot(p, camera.right) * scale) + size / 2,
                       y: CGFloat(-dot(p, camera.up) * scale) + size / 2)
    }

    private struct Polygon: Shape {
        let points: [CGPoint]
        func path(in rect: CGRect) -> Path {
            var path = Path()
            path.addLines(points)
            path.closeSubpath()
            return path
        }
    }
}

/// X, Y, and Z drawn from a corner, turned with the camera (red, green, blue).
public struct AxisIndicator: View {
    private let viewport: ViewportProxy
    @ScaledMetric(relativeTo: .caption) private var size: CGFloat = 56

    public init(_ viewport: ViewportProxy) { self.viewport = viewport }

    public var body: some View {
        let camera = viewport.camera
        let axes: [(String, SIMD3<Float>, Color)] = [("X", SIMD3(1, 0, 0), .red), ("Y", SIMD3(0, 1, 0), .green),
                                                      ("Z", SIMD3(0, 0, 1), .blue)]
        let center = CGPoint(x: size / 2, y: size / 2)
        ZStack {
            ForEach(axes.sorted { dot($0.1, camera.forward) > dot($1.1, camera.forward) }, id: \.0) { name, axis, color in
                let end = CGPoint(x: center.x + CGFloat(dot(axis, camera.right)) * size * 0.36,
                                  y: center.y - CGFloat(dot(axis, camera.up)) * size * 0.36)
                Path { path in
                    path.move(to: center)
                    path.addLine(to: end)
                }
                .stroke(color, style: StrokeStyle(lineWidth: 2.5, lineCap: .round))
                Text(name)
                    .font(.caption2.weight(.bold))
                    .foregroundStyle(color)
                    .position(x: center.x + (end.x - center.x) * 1.3, y: center.y + (end.y - center.y) * 1.3)
            }
        }
        .frame(width: size, height: size)
        .accessibilityHidden(true)
    }
}

/// A bar of a round length (1, 2 or 5 × 10ⁿ mm) at the target's depth.
public struct ScaleBar: View {
    private let viewport: ViewportProxy
    @ScaledMetric(relativeTo: .caption) private var preferredWidth: CGFloat = 96

    public init(_ viewport: ViewportProxy) { self.viewport = viewport }

    /// The longest round length that fits `maxPoints` at `millimetersPerPoint`.
    static func length(maxPoints: CGFloat, millimetersPerPoint: Float) -> Float {
        let limit = Float(maxPoints) * millimetersPerPoint
        guard limit > 0, limit.isFinite else { return 1 }
        let power = pow(10, (log10(limit)).rounded(.down))
        return [5, 2, 1].map { $0 * power }.first { $0 <= limit } ?? power
    }

    public var body: some View {
        let camera = viewport.camera
        let perPoint = camera.worldPerPoint(atDepth: camera.distance, viewHeight: viewport.size.height)
        let millimeters = Self.length(maxPoints: preferredWidth, millimetersPerPoint: perPoint)
        let width = CGFloat(millimeters / perPoint)
        VStack(alignment: .trailing, spacing: 2) {
            Text(Measurement(value: Double(millimeters), unit: UnitLength.millimeters),
                 format: .measurement(width: .abbreviated, usage: .asProvided))
                .font(.caption2.monospacedDigit())
            Rectangle()
                .frame(width: width, height: 3)
                .overlay(alignment: .leading) { Rectangle().frame(width: 1, height: 8) }
                .overlay(alignment: .trailing) { Rectangle().frame(width: 1, height: 8) }
        }
        .foregroundStyle(.secondary)
        .accessibilityElement(children: .combine)
    }
}
#endif
