// SPDX-License-Identifier: MPL-2.0
#if canImport(AppKit) && canImport(SwiftUI) && !targetEnvironment(macCatalyst)
import AppKit
import SwiftUI

/// The gesture layer over a viewport's drawing.
struct ViewportInputLayer: NSViewRepresentable {
    let state: ViewportInputLayerState
    let onKeyPress: (@MainActor (ViewportInput.KeyPress) -> Bool)?

    func makeNSView(context: Context) -> ViewportInputView {
        let view = ViewportInputView(model: state.model)
        updateNSView(view, context: context)
        return view
    }

    func updateNSView(_ view: ViewportInputView, context: Context) {
        view.onKeyPress = onKeyPress
        state.apply(animated: context.transaction.animation != nil && !context.transaction.disablesAnimations)
    }
}

/// Mouse, trackpad, and keyboard events, in flipped coordinates (origin top-left) like UIKit's.
final class ViewportInputView: NSView {
    let model: ViewportState
    var onKeyPress: (@MainActor (ViewportInput.KeyPress) -> Bool)?
    private var input: ViewportInput { model.input }
    private var dragStart = CGPoint.zero
    private var dragging: ViewportInput.DragSource?
    private var magnification: CGFloat = 1
    private var rotation: CGFloat = 0
    private var pinching = false

    init(model: ViewportState) {
        self.model = model
        super.init(frame: .zero)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("init(coder:) is not supported") }

    override var acceptsFirstResponder: Bool { true }
    override var isFlipped: Bool { true }

    override func layout() {
        super.layout()
        model.size = bounds.size
        input.viewSize = bounds.size
    }

    override func updateTrackingAreas() {
        super.updateTrackingAreas()
        trackingAreas.forEach(removeTrackingArea)
        addTrackingArea(NSTrackingArea(rect: bounds, options: [.mouseMoved, .mouseEnteredAndExited, .activeInKeyWindow, .inVisibleRect],
                                       owner: self))
    }

    private func location(_ event: NSEvent) -> CGPoint { convert(event.locationInWindow, from: nil) }

    private func modifiers(_ event: NSEvent) -> ViewportInput.KeyPress.Modifiers {
        let flags = event.modifierFlags.intersection(.deviceIndependentFlagsMask)
        var modifiers: ViewportInput.KeyPress.Modifiers = []
        if flags.contains(.shift) { modifiers.insert(.shift) }
        if flags.contains(.control) { modifiers.insert(.control) }
        if flags.contains(.option) { modifiers.insert(.option) }
        if flags.contains(.command) { modifiers.insert(.command) }
        return modifiers
    }

    // MARK: Buttons

    override func mouseDown(with event: NSEvent) {
        window?.makeFirstResponder(self)
        dragStart = location(event)
        dragging = nil
        if event.clickCount == 2 { input.doubleTap(at: dragStart) }
    }

    override func mouseDragged(with event: NSEvent) { drag(.primaryButton, event) }

    override func mouseUp(with event: NSEvent) {
        if dragging != nil {
            input.dragEnded(.primaryButton)
            dragging = nil
        } else if event.clickCount == 1 {
            input.tap(at: location(event))
        }
    }

    override func rightMouseDown(with event: NSEvent) {
        window?.makeFirstResponder(self)
        dragStart = location(event)
        dragging = nil
    }

    override func rightMouseDragged(with event: NSEvent) { drag(.secondaryButton, event) }

    override func rightMouseUp(with event: NSEvent) {
        if dragging != nil { input.dragEnded(.secondaryButton) }
        dragging = nil
    }

    override func otherMouseDown(with event: NSEvent) { rightMouseDown(with: event) }
    override func otherMouseDragged(with event: NSEvent) { rightMouseDragged(with: event) }
    override func otherMouseUp(with event: NSEvent) { rightMouseUp(with: event) }

    override func mouseMoved(with event: NSEvent) { input.hover(at: location(event), source: .primaryButton) }
    override func mouseExited(with event: NSEvent) { input.hover(at: nil) }

    private func drag(_ source: ViewportInput.DragSource, _ event: NSEvent) {
        if dragging == nil {
            dragging = source
            input.dragBegan(source, at: dragStart, location: dragStart, modifiers: modifiers(event))
        }
        input.dragChanged(source, to: location(event), snapping: !event.modifierFlags.contains(.shift))
    }

    // MARK: Trackpad and wheel

    override func scrollWheel(with event: NSEvent) {
        if event.hasPreciseScrollingDeltas {
            input.scroll(by: CGSize(width: event.scrollingDeltaX, height: event.scrollingDeltaY))
        } else {
            input.zoom(steps: Float(event.scrollingDeltaY), toward: location(event))
        }
    }

    override func magnify(with event: NSEvent) {
        switch event.phase {
        case .began:
            magnification = 1
            beginPinch(event)
        case .changed:
            magnification *= 1 + event.magnification
            input.pinchChanged(scale: magnification, translation: .zero, rotation: rotation)
        default:
            endPinch()
        }
    }

    override func rotate(with event: NSEvent) {
        guard input.allowsRoll else { return }
        switch event.phase {
        case .began:
            rotation = 0
            beginPinch(event)
        case .changed:
            // AppKit's rotation is in degrees, counterclockwise.
            rotation -= CGFloat(event.rotation) * .pi / 180
            input.pinchChanged(scale: magnification, translation: .zero, rotation: rotation)
        default:
            endPinch()
        }
    }

    private func beginPinch(_ event: NSEvent) {
        guard !pinching else { return }
        pinching = true
        input.pinchBegan(at: location(event))
    }

    private func endPinch() {
        guard pinching else { return }
        pinching = false
        magnification = 1
        rotation = 0
        input.pinchEnded()
    }

    // MARK: Keys

    override func keyDown(with event: NSEvent) {
        let key: ViewportInput.KeyPress.Key
        switch event.specialKey {
        case .upArrow?: key = .upArrow
        case .downArrow?: key = .downArrow
        case .leftArrow?: key = .leftArrow
        case .rightArrow?: key = .rightArrow
        case .home?: key = .home
        case .end?: key = .end
        default: key = .character(event.charactersIgnoringModifiers ?? "")
        }
        if input.keyPressed(ViewportInput.KeyPress(key, modifiers: modifiers(event)), app: onKeyPress) { return }
        super.keyDown(with: event)
    }
}
#endif
