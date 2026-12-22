// SPDX-License-Identifier: MPL-2.0
import Foundation
#if canImport(CoreGraphics)
import CoreGraphics
#endif
import Sampo3D

/// Still images of meshes, for thumbnails, Quick Look previews, file lists, and sharing.
///
/// Drawn on the CPU with a depth buffer, a light over the viewer's shoulder, and 2×2
/// supersampling, so it works anywhere: in a Quick Look extension, on a server, on Linux, with
/// no GPU. A million-triangle mesh takes well under a second at 512 points.
///
/// ```swift
/// let mesh = try ViewportMesh(contentsOf: url)
/// let image = ViewportSnapshot.render(mesh, width: 512, height: 512)
/// let thumbnail = image.cgImage
/// ```
public enum ViewportSnapshot {
    /// A part to draw and where it goes.
    public struct Item: Sendable {
        public var part: ViewportMesh.Part
        /// Moves the part's positions into the world (identity by default).
        public var transform: @Sendable (SIMD3<Float>) -> SIMD3<Float>

        public init(_ part: ViewportMesh.Part, transform: @escaping @Sendable (SIMD3<Float>) -> SIMD3<Float> = { $0 }) {
            self.part = part
            self.transform = transform
        }
    }

    /// Colors for parts without their own, and the background.
    public struct Style: Sendable {
        /// Linear RGBA for parts with no color.
        public var defaultColor = SIMD4<Float>(0.55, 0.62, 0.72, 1)
        /// Linear RGBA behind the mesh; transparent by default.
        public var background = SIMD4<Float>(0, 0, 0, 0)
        public init() {}
    }

    /// Draws a whole mesh from its home view (or `camera`) into a `width` × `height` image.
    public static func render(_ mesh: ViewportMesh, width: Int, height: Int, camera: ViewportCamera? = nil,
                              style: Style = Style()) -> ViewportImage {
        render(mesh.parts.map { Item($0) }, width: width, height: height, camera: camera, style: style)
    }

    /// Draws parts into a `width` × `height` image, from `camera` or from the view that fits them.
    public static func render(_ items: [Item], width: Int, height: Int, camera: ViewportCamera? = nil,
                              style: Style = Style()) -> ViewportImage {
        let width = max(width, 1), height = max(height, 1)
        let scale = 2
        let w = width * scale, h = height * scale
        let size = CGSize(width: w, height: h)
        let world = items.map { item in item.part.positions.map(item.transform) }
        guard let bounds = ViewportBounds(world.joined()) else {
            return ViewportImage(width: width, height: height, background: style.background)
        }
        let view = camera ?? ViewportCamera.home(fitting: bounds, in: size)
        let light = normalize3(view.backward + view.up * 0.6 + view.right * 0.3)

        var depth = [Float](repeating: .infinity, count: w * h)
        let background = SIMD4<Float>(style.background.x * style.background.w, style.background.y * style.background.w,
                                      style.background.z * style.background.w, style.background.w)
        var color = [SIMD4<Float>](repeating: background, count: w * h)
        for (item, positions) in zip(items, world) {
            let part = item.part
            let projected = positions.map { view.project($0, in: size) }
            for t in stride(from: 0, to: part.indices.count - 2, by: 3) {
                let i0 = Int(part.indices[t]), i1 = Int(part.indices[t + 1]), i2 = Int(part.indices[t + 2])
                guard i0 < positions.count, i1 < positions.count, i2 < positions.count,
                      let a = projected[i0], let b = projected[i1], let c = projected[i2] else { continue }
                let normal = faceNormal(positions[i0], positions[i1], positions[i2])
                let lambert = abs((normal * light).sum())
                var base = part.color ?? style.defaultColor
                if let colors = part.colors, colors.count == positions.count {
                    base = (colors[i0] + colors[i1] + colors[i2]) / 3
                }
                let shade = SIMD4<Float>(repeating: 0.25 + 0.75 * lambert)
                let rgb = base * shade
                let fill = SIMD4<Float>(rgb.x * base.w, rgb.y * base.w, rgb.z * base.w, base.w)
                rasterize(a, b, c, w: w, h: h) { x, y, z in
                    let index = y * w + x
                    if z < depth[index] {
                        depth[index] = z
                        color[index] = fill
                    }
                }
            }
        }
        // 2×2 down to the requested size, then sRGB.
        var pixels = [UInt8](repeating: 0, count: width * height * 4)
        for y in 0..<height {
            for x in 0..<width {
                var sum = SIMD4<Float>.zero
                for dy in 0..<scale { for dx in 0..<scale { sum += color[(y * scale + dy) * w + x * scale + dx] } }
                let average = sum / Float(scale * scale)
                let index = (y * width + x) * 4
                let alpha = average.w
                pixels[index] = encode(alpha > 0 ? average.x / alpha : 0, alpha)
                pixels[index + 1] = encode(alpha > 0 ? average.y / alpha : 0, alpha)
                pixels[index + 2] = encode(alpha > 0 ? average.z / alpha : 0, alpha)
                pixels[index + 3] = UInt8((min(max(alpha, 0), 1) * 255).rounded())
            }
        }
        return ViewportImage(width: width, height: height, pixels: pixels)
    }

    /// Fills a triangle with interpolated depth (perspective-correct).
    private static func rasterize(_ a: (point: CGPoint, depth: Float), _ b: (point: CGPoint, depth: Float),
                                  _ c: (point: CGPoint, depth: Float), w: Int, h: Int,
                                  _ plot: (Int, Int, Float) -> Void) {
        let ax = Float(a.point.x), ay = Float(a.point.y), bx = Float(b.point.x), by = Float(b.point.y)
        let cx = Float(c.point.x), cy = Float(c.point.y)
        let area = (bx - ax) * (cy - ay) - (by - ay) * (cx - ax)
        guard abs(area) > 1e-9 else { return }
        let minX = max(Int(min(ax, bx, cx).rounded(.down)), 0), maxX = min(Int(max(ax, bx, cx).rounded(.up)), w - 1)
        let minY = max(Int(min(ay, by, cy).rounded(.down)), 0), maxY = min(Int(max(ay, by, cy).rounded(.up)), h - 1)
        guard minX <= maxX, minY <= maxY else { return }
        let ia = 1 / a.depth, ib = 1 / b.depth, ic = 1 / c.depth
        for y in minY...maxY {
            let py = Float(y) + 0.5
            for x in minX...maxX {
                let px = Float(x) + 0.5
                let w0 = ((bx - px) * (cy - py) - (by - py) * (cx - px)) / area
                let w1 = ((cx - px) * (ay - py) - (cy - py) * (ax - px)) / area
                let w2 = 1 - w0 - w1
                guard w0 >= 0, w1 >= 0, w2 >= 0 else { continue }
                plot(x, y, 1 / (w0 * ia + w1 * ib + w2 * ic))
            }
        }
    }

    private static func encode(_ linear: Float, _ alpha: Float) -> UInt8 {
        let c = min(max(linear, 0), 1)
        let srgb = c <= 0.0031308 ? c * 12.92 : 1.055 * pow(c, 1 / 2.4) - 0.055
        return UInt8((srgb * min(max(alpha, 0), 1) * 255).rounded())
    }

    private static func normalize3(_ v: SIMD3<Float>) -> SIMD3<Float> {
        let length = (v * v).sum().squareRoot()
        return length > 0 ? v / length : v
    }
}

/// An RGBA image, 8 bits a channel, sRGB, alpha premultiplied, rows top to bottom.
public struct ViewportImage: Hashable, Sendable {
    public let width: Int
    public let height: Int
    /// `width × height × 4` bytes.
    public let pixels: [UInt8]

    public init(width: Int, height: Int, pixels: [UInt8]) {
        precondition(pixels.count == width * height * 4, "an RGBA image needs width × height × 4 bytes")
        self.width = width
        self.height = height
        self.pixels = pixels
    }

    init(width: Int, height: Int, background: SIMD4<Float>) {
        let byte = { (c: Float) in UInt8((min(max(c, 0), 1) * 255).rounded()) }
        let pixel = [byte(background.x * background.w), byte(background.y * background.w),
                     byte(background.z * background.w), byte(background.w)]
        self.init(width: width, height: height, pixels: Array([[UInt8]](repeating: pixel, count: width * height).joined()))
    }

    /// The pixel at `x`, `y` as RGBA bytes.
    public subscript(x: Int, y: Int) -> SIMD4<UInt8> {
        let i = (y * width + x) * 4
        return SIMD4(pixels[i], pixels[i + 1], pixels[i + 2], pixels[i + 3])
    }

    #if canImport(CoreGraphics)
    /// The image for UIKit, AppKit, SwiftUI, or Quick Look.
    public var cgImage: CGImage? {
        guard let provider = CGDataProvider(data: Data(pixels) as CFData) else { return nil }
        return CGImage(width: width, height: height, bitsPerComponent: 8, bitsPerPixel: 32, bytesPerRow: width * 4,
                       space: CGColorSpace(name: CGColorSpace.sRGB)!,
                       bitmapInfo: CGBitmapInfo(rawValue: CGImageAlphaInfo.premultipliedLast.rawValue),
                       provider: provider, decode: nil, shouldInterpolate: true, intent: .defaultIntent)
    }
    #endif
}
