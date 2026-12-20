// SPDX-License-Identifier: MPL-2.0
#if canImport(UIKit) && canImport(Sampo3DRenderFFI)
import OSLog
import QuartzCore
import SwiftUI
import UIKit

/// A view backed by a `CAMetalLayer` that draws a `RenderScene`. It draws once per display
/// frame while something changed (up to 120 Hz on ProMotion screens, with
/// `CADisableMinimumFrameDurationOnPhone` in the app's Info.plist) and never otherwise.
/// Takes no touches: gestures belong to the view above it.
public final class RenderSurfaceView: UIView {
    override public class var layerClass: AnyClass { CAMetalLayer.self }
    private var metalLayer: CAMetalLayer { layer as! CAMetalLayer }

    public let scene: RenderScene
    /// The camera for a frame of the given size in points; nil skips the frame.
    public var frameProvider: ((CGSize) -> RenderFrame?)?
    /// Called after each frame with the seconds the draw call took on the CPU.
    public var onFrame: ((Double) -> Void)?
    private var target: RenderTarget?
    private var displayLink: CADisplayLink?
    private var needsDraw = false
    /// Frames still to draw whether or not anything changed: a frame presented while the
    /// view is still being attached or animated in (a sheet, a full-screen cover) can be lost.
    private var settlingFrames = 0

    public init(scene: RenderScene) {
        self.scene = scene
        super.init(frame: .zero)
        isUserInteractionEnabled = false
        isOpaque = true
        scene.onChange = { [weak self] in self?.setNeedsRender() }
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("init(coder:) is not supported") }

    /// Draws a new frame at the next display refresh.
    public func setNeedsRender() {
        needsDraw = true
        displayLink?.isPaused = false
    }

    override public func layoutSubviews() {
        super.layoutSubviews()
        settle()
    }

    private func settle() {
        settlingFrames = 30
        setNeedsRender()
    }

    override public func didMoveToWindow() {
        super.didMoveToWindow()
        displayLink?.invalidate()
        displayLink = nil
        guard let window else {
            target = nil
            return
        }
        contentScaleFactor = window.screen.scale
        let link = CADisplayLink(target: DisplayLinkProxy(self), selector: #selector(DisplayLinkProxy.step(_:)))
        link.preferredFrameRateRange = CAFrameRateRange(minimum: 80, maximum: 120, preferred: 120)
        link.add(to: .main, forMode: .common)
        displayLink = link
        settle()
    }

    fileprivate func step(_ link: CADisplayLink) {
        guard needsDraw || settlingFrames > 0 else {
            link.isPaused = true
            return
        }
        needsDraw = false
        settlingFrames = max(settlingFrames - 1, 0)
        draw()
    }

    /// Draws now, whether or not anything changed.
    public func draw() {
        guard window != nil, bounds.width > 0, bounds.height > 0, let frame = frameProvider?(bounds.size) else { return }
        let scale = contentScaleFactor
        let width = UInt32(max(bounds.width * scale, 1)), height = UInt32(max(bounds.height * scale, 1))
        do {
            if let target {
                try target.resize(width: width, height: height)
            } else {
                target = try RenderTarget(context: scene.context, metalLayer: Unmanaged.passUnretained(metalLayer).toOpaque(),
                                          width: width, height: height)
            }
            let start = CACurrentMediaTime()
            try target?.draw(scene, frame: frame)
            onFrame?(CACurrentMediaTime() - start)
        } catch {
            Logger.render.error("The wgpu renderer couldn't draw: \(String(describing: error))")
        }
    }
}

/// Holds the view weakly, so the display link (which retains its target) doesn't keep it alive.
@MainActor
private final class DisplayLinkProxy: NSObject {
    weak var owner: RenderSurfaceView?
    init(_ owner: RenderSurfaceView) { self.owner = owner }
    @objc func step(_ link: CADisplayLink) {
        guard let owner else { return link.invalidate() }
        owner.step(link)
    }
}

/// A `RenderSurfaceView` in SwiftUI.
public struct RenderSurface: UIViewRepresentable {
    private let scene: RenderScene
    private let frameProvider: (CGSize) -> RenderFrame?
    private let onFrame: ((Double) -> Void)?

    public init(scene: RenderScene, onFrame: ((Double) -> Void)? = nil, frame: @escaping (CGSize) -> RenderFrame?) {
        self.scene = scene
        self.frameProvider = frame
        self.onFrame = onFrame
    }

    public func makeUIView(context: Context) -> RenderSurfaceView {
        let view = RenderSurfaceView(scene: scene)
        view.frameProvider = frameProvider
        view.onFrame = onFrame
        return view
    }

    public func updateUIView(_ view: RenderSurfaceView, context: Context) {
        view.frameProvider = frameProvider
        view.onFrame = onFrame
        view.setNeedsRender()
    }
}
#endif
