// SPDX-License-Identifier: MPL-2.0
#if canImport(UIKit) && canImport(SwiftUI)
import SwiftUI
import UIKit

/// The gesture layer over a viewport's drawing.
struct ViewportInputLayer: UIViewRepresentable {
    let state: ViewportInputLayerState
    let onKeyPress: (@MainActor (ViewportInput.KeyPress) -> Bool)?

    func makeUIView(context: Context) -> ViewportInputView {
        let view = ViewportInputView(model: state.model)
        updateUIView(view, context: context)
        return view
    }

    func updateUIView(_ view: ViewportInputView, context: Context) {
        view.onKeyPress = onKeyPress
        state.apply(animated: context.transaction.animation != nil && !context.transaction.disablesAnimations)
        view.undoTaps.forEach { $0.isEnabled = state.model.input.undoTapsEnabled }
        view.twist?.isEnabled = state.model.input.allowsRoll
    }
}

/// UIKit gesture recognizers, because SwiftUI's gestures don't expose what the rules need: the
/// touch type (finger or Pencil), mouse buttons, wheel versus trackpad scrolling, the number
/// of fingers in a tap, and two-finger pans (docs/decisions.md, VK-4).
final class ViewportInputView: UIView, UIGestureRecognizerDelegate, UIPencilInteractionDelegate {
    let model: ViewportState
    var onKeyPress: (@MainActor (ViewportInput.KeyPress) -> Bool)?
    private(set) var undoTaps: [UITapGestureRecognizer] = []
    private(set) weak var twist: UIRotationGestureRecognizer?
    private var input: ViewportInput { model.input }

    private var touchDown: [ObjectIdentifier: CGPoint] = [:]
    private weak var touchPan: UIPanGestureRecognizer?
    private weak var pencilPan: UIPanGestureRecognizer?
    private weak var twoFingerPan: UIPanGestureRecognizer?
    private weak var pinch: UIPinchGestureRecognizer?
    private var pointerSource = ViewportInput.DragSource.primaryButton
    private var twoFingerScale: CGFloat = 1
    private var twoFingerTranslation = CGPoint.zero
    private var twoFingerRotation: CGFloat = 0
    private var twoFingerActive = false

    init(model: ViewportState) {
        self.model = model
        super.init(frame: .zero)
        backgroundColor = .clear
        isMultipleTouchEnabled = true
        installGestures()
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("init(coder:) is not supported") }

    override var canBecomeFirstResponder: Bool { true }

    override func didMoveToWindow() {
        super.didMoveToWindow()
        if window != nil { becomeFirstResponder() }
    }

    override func layoutSubviews() {
        super.layoutSubviews()
        model.size = bounds.size
        input.viewSize = bounds.size
    }

    private func installGestures() {
        func touches(_ types: UITouch.TouchType...) -> [NSNumber] { types.map { NSNumber(value: $0.rawValue) } }

        let touch = UIPanGestureRecognizer(target: self, action: #selector(drag(_:)))
        touch.maximumNumberOfTouches = 1
        touch.allowedTouchTypes = touches(.direct)
        touchPan = touch
        let pencil = UIPanGestureRecognizer(target: self, action: #selector(drag(_:)))
        pencil.maximumNumberOfTouches = 1
        pencil.allowedTouchTypes = touches(.pencil)
        pencilPan = pencil
        let pointer = UIPanGestureRecognizer(target: self, action: #selector(pointerDrag(_:)))
        pointer.allowedTouchTypes = touches(.indirectPointer)
        let longPress = UILongPressGestureRecognizer(target: self, action: #selector(longPress(_:)))
        longPress.minimumPressDuration = 0.35
        longPress.allowedTouchTypes = touches(.direct)

        let twoFingers = UIPanGestureRecognizer(target: self, action: #selector(twoFingers(_:)))
        twoFingers.minimumNumberOfTouches = 2
        twoFingers.maximumNumberOfTouches = 2
        twoFingers.allowedTouchTypes = touches(.direct)
        twoFingerPan = twoFingers
        let pinch = UIPinchGestureRecognizer(target: self, action: #selector(twoFingers(_:)))
        self.pinch = pinch
        let twist = UIRotationGestureRecognizer(target: self, action: #selector(twoFingers(_:)))
        twist.isEnabled = false
        self.twist = twist

        let scroll = UIPanGestureRecognizer(target: self, action: #selector(scroll(_:)))
        scroll.allowedScrollTypesMask = .continuous
        scroll.allowedTouchTypes = []
        let wheel = UIPanGestureRecognizer(target: self, action: #selector(wheel(_:)))
        wheel.allowedScrollTypesMask = .discrete
        wheel.allowedTouchTypes = []

        let tap = UITapGestureRecognizer(target: self, action: #selector(tap(_:)))
        let doubleTap = UITapGestureRecognizer(target: self, action: #selector(doubleTap(_:)))
        doubleTap.numberOfTapsRequired = 2
        let undo = UITapGestureRecognizer(target: self, action: #selector(multiFingerTap(_:)))
        undo.numberOfTouchesRequired = 2
        undo.allowedTouchTypes = touches(.direct)
        let redo = UITapGestureRecognizer(target: self, action: #selector(multiFingerTap(_:)))
        redo.numberOfTouchesRequired = 3
        redo.allowedTouchTypes = touches(.direct)
        undo.require(toFail: redo)
        undoTaps = [undo, redo]
        undoTaps.forEach { $0.isEnabled = false }

        let hover = UIHoverGestureRecognizer(target: self, action: #selector(hover(_:)))

        for recognizer in [touch, pencil, pointer, longPress, twoFingers, pinch, twist, scroll, wheel, tap, doubleTap,
                           undo, redo, hover] {
            recognizer.delegate = self
            addGestureRecognizer(recognizer)
        }
        let pencilInteraction = UIPencilInteraction()
        pencilInteraction.delegate = self
        addInteraction(pencilInteraction)
    }

    // MARK: Delegate

    func gestureRecognizer(_ recognizer: UIGestureRecognizer, shouldReceive touch: UITouch) -> Bool {
        if touchDown[ObjectIdentifier(recognizer)] == nil || recognizer.numberOfTouches == 0 {
            touchDown[ObjectIdentifier(recognizer)] = touch.location(in: self)
        }
        return true
    }

    func gestureRecognizer(_ recognizer: UIGestureRecognizer,
                           shouldRecognizeSimultaneouslyWith other: UIGestureRecognizer) -> Bool {
        // The Pencil and hovering work alongside fingers; two-finger pan, pinch, and twist run
        // together and take over from a one-finger orbit (ViewportInput decides when they may).
        if recognizer === pencilPan || other === pencilPan { return true }
        if recognizer is UIHoverGestureRecognizer || other is UIHoverGestureRecognizer { return true }
        let twoFinger: (UIGestureRecognizer) -> Bool = { $0 === self.twoFingerPan || $0 === self.pinch || $0 === self.twist }
        if twoFinger(recognizer) && twoFinger(other) { return true }
        return (recognizer === touchPan && twoFinger(other)) || (other === touchPan && twoFinger(recognizer))
    }

    // MARK: Actions

    private func start(of recognizer: UIGestureRecognizer) -> CGPoint {
        touchDown[ObjectIdentifier(recognizer)] ?? recognizer.location(in: self)
    }

    private func modifiers(_ flags: UIKeyModifierFlags) -> ViewportInput.KeyPress.Modifiers {
        var modifiers: ViewportInput.KeyPress.Modifiers = []
        if flags.contains(.shift) { modifiers.insert(.shift) }
        if flags.contains(.control) { modifiers.insert(.control) }
        if flags.contains(.alternate) { modifiers.insert(.option) }
        if flags.contains(.command) { modifiers.insert(.command) }
        return modifiers
    }

    private func track(_ recognizer: UIGestureRecognizer, _ source: ViewportInput.DragSource) {
        let location = recognizer.location(in: self)
        switch recognizer.state {
        case .began:
            becomeFirstResponder()
            if input.dragBegan(source, at: start(of: recognizer), location: location,
                               modifiers: modifiers(recognizer.modifierFlags)), source == .longPress {
                UIImpactFeedbackGenerator(style: .medium).impactOccurred()
            }
        case .changed:
            input.dragChanged(source, to: location, snapping: !recognizer.modifierFlags.contains(.shift))
        case .ended:
            let velocity = (recognizer as? UIPanGestureRecognizer)?.velocity(in: self) ?? .zero
            input.dragEnded(source, velocity: CGSize(width: velocity.x, height: velocity.y))
            touchDown[ObjectIdentifier(recognizer)] = nil
        default:
            input.dragEnded(source, cancelled: true)
            touchDown[ObjectIdentifier(recognizer)] = nil
        }
    }

    @objc private func drag(_ recognizer: UIPanGestureRecognizer) {
        track(recognizer, recognizer === pencilPan ? .pencil : .touch)
    }

    @objc private func pointerDrag(_ recognizer: UIPanGestureRecognizer) {
        if recognizer.state == .began {
            let secondary = !recognizer.buttonMask.isDisjoint(with: [.secondary, .button(3)])
            pointerSource = secondary ? .secondaryButton : .primaryButton
        }
        track(recognizer, pointerSource)
    }

    @objc private func longPress(_ recognizer: UILongPressGestureRecognizer) { track(recognizer, .longPress) }

    /// Pan, pinch, and twist run together and move the camera as one gesture.
    @objc private func twoFingers(_ recognizer: UIGestureRecognizer) {
        let running: (UIGestureRecognizer?) -> Bool = { $0.map { [.began, .changed].contains($0.state) } ?? false }
        if let pinch = recognizer as? UIPinchGestureRecognizer, running(pinch) { twoFingerScale = pinch.scale }
        if let pan = recognizer as? UIPanGestureRecognizer, running(pan) { twoFingerTranslation = pan.translation(in: self) }
        if let twist = recognizer as? UIRotationGestureRecognizer, running(twist) { twoFingerRotation = twist.rotation }
        if running(twoFingerPan) || running(pinch) || running(twist) {
            if !twoFingerActive {
                twoFingerActive = true
                twoFingerScale = running(pinch) ? pinch?.scale ?? 1 : 1
                twoFingerTranslation = running(twoFingerPan) ? twoFingerPan?.translation(in: self) ?? .zero : .zero
                twoFingerRotation = running(twist) ? twist?.rotation ?? 0 : 0
                becomeFirstResponder()
                input.pinchBegan(at: recognizer.location(in: self))
            }
            input.pinchChanged(scale: twoFingerScale,
                               translation: CGSize(width: twoFingerTranslation.x, height: twoFingerTranslation.y),
                               rotation: twoFingerRotation)
        } else if twoFingerActive {
            twoFingerActive = false
            input.pinchEnded()
        }
    }

    @objc private func scroll(_ recognizer: UIPanGestureRecognizer) {
        guard recognizer.state == .changed else { return }
        let translation = recognizer.translation(in: self)
        input.scroll(by: CGSize(width: translation.x, height: translation.y))
        recognizer.setTranslation(.zero, in: self)
    }

    @objc private func wheel(_ recognizer: UIPanGestureRecognizer) {
        guard recognizer.state == .changed else { return }
        input.zoom(steps: Float(recognizer.translation(in: self).y) / 10, toward: recognizer.location(in: self))
        recognizer.setTranslation(.zero, in: self)
    }

    @objc private func tap(_ recognizer: UITapGestureRecognizer) { input.tap(at: recognizer.location(in: self)) }
    @objc private func doubleTap(_ recognizer: UITapGestureRecognizer) { input.doubleTap(at: recognizer.location(in: self)) }
    @objc private func multiFingerTap(_ recognizer: UITapGestureRecognizer) {
        input.multiFingerTap(touches: recognizer.numberOfTouchesRequired)
    }

    @objc private func hover(_ recognizer: UIHoverGestureRecognizer) {
        switch recognizer.state {
        case .began, .changed:
            // A hovering Pencil reports a height above the screen; a pointer doesn't.
            var source = ViewportInput.DragSource.primaryButton
            if recognizer.zOffset > 0 { source = .pencil }
            input.hover(at: recognizer.location(in: self), source: source)
        default:
            input.hover(at: nil)
        }
    }

    // MARK: Apple Pencil

    @available(iOS 17.5, *)
    func pencilInteraction(_ interaction: UIPencilInteraction, didReceiveTap tap: UIPencilInteraction.Tap) {
        input.pencilAction()
    }

    @available(iOS 17.5, *)
    func pencilInteraction(_ interaction: UIPencilInteraction, didReceiveSqueeze squeeze: UIPencilInteraction.Squeeze) {
        if squeeze.phase == .ended { input.pencilAction() }
    }

    // MARK: Keys

    override var keyCommands: [UIKeyCommand]? {
        var commands: [UIKeyCommand] = []
        func add(_ key: String, _ modifiers: UIKeyModifierFlags = [], _ title: String? = nil) {
            let command = UIKeyCommand(input: key, modifierFlags: modifiers, action: #selector(key(_:)))
            if let title { command.discoverabilityTitle = title }
            command.wantsPriorityOverSystemBehavior = true
            commands.append(command)
        }
        for arrow in [UIKeyCommand.inputUpArrow, UIKeyCommand.inputDownArrow, UIKeyCommand.inputLeftArrow,
                      UIKeyCommand.inputRightArrow] {
            for modifiers: UIKeyModifierFlags in [[], .alternate, .shift, .control] { add(arrow, modifiers) }
        }
        if onKeyPress != nil {
            add(UIKeyCommand.inputHome)
            add(UIKeyCommand.inputEnd)
        }
        add("=", .command, String(localized: "Zoom In", bundle: .module, comment: "Key command"))
        add("+", .command)
        add("-", .command, String(localized: "Zoom Out", bundle: .module, comment: "Key command"))
        // ⌘0 only: ⌘1… belong to the app.
        add("0", .command, String(localized: "Reset View", bundle: .module, comment: "Key command"))
        return commands
    }

    @objc private func key(_ command: UIKeyCommand) {
        let key: ViewportInput.KeyPress.Key = switch command.input {
        case UIKeyCommand.inputUpArrow: .upArrow
        case UIKeyCommand.inputDownArrow: .downArrow
        case UIKeyCommand.inputLeftArrow: .leftArrow
        case UIKeyCommand.inputRightArrow: .rightArrow
        case UIKeyCommand.inputHome: .home
        case UIKeyCommand.inputEnd: .end
        default: .character(command.input ?? "")
        }
        input.keyPressed(ViewportInput.KeyPress(key, modifiers: modifiers(command.modifierFlags)), app: onKeyPress)
    }
}
#endif
