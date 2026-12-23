import AppKit
import LoomCore
@_exported import LoomCoreAnimationCA
@_exported import LoomGeometry
@_exported import protocol LoomCore.LoomFocusTarget
@_exported import protocol LoomCore.LoomHost
@_exported import protocol LoomCore.LoomHostLayer
@_exported import protocol LoomCore.LoomHostWindow
@_exported import enum LoomCore.LoomEventKind
@_exported import struct LoomCore.LoomEventPhase
@_exported import protocol LoomCore.LoomInputEvent
@_exported import struct LoomCore.LoomModifierFlags

public extension LoomDrawerMotion {
    func move(_ host: LoomHost, to frame: CGRect) {
        guard duration > 0, let view = host as? NSView else { host.frame = frame; return }
        NSAnimationContext.runAnimationGroup { context in
            context.duration = duration
            context.timingFunction = enter
            view.animator().frame = frame
        }
    }
}

extension LoomHost {
    var displayScopeAnchor: AnyObject? {
        guard let view = self as? NSView, let window = view.window else { return nil }
        var anchor: AnyObject = window
        var current: NSView? = view
        while let candidate = current {
            if candidate is NSScrollView {
                anchor = candidate
            }
            current = candidate.superview
        }
        return anchor
    }
}

public extension LoomView {
    @_spi(LoomTools) static var input: LoomInputHost = LoomAppKitInput()

    static var scrollInverted: () -> Bool = { System.isScrollInverted }
    static var isScrollInverted: Bool { scrollInverted() }

    var pressTapEvent: NSEvent? { LoomOpeningPress.event(for: self) as? NSEvent }

    static func keyModifiers(_ flags: NSEvent.ModifierFlags) -> Value { keyModifiers(LoomModifierFlags(flags)) }

    internal static func fieldKeyName(_ selector: Selector, event: LoomInputEvent?) -> String? {
        switch selector {
        case #selector(NSResponder.moveUp(_:)): return "up"
        case #selector(NSResponder.moveDown(_:)): return "down"
        case #selector(NSResponder.insertTab(_:)), #selector(NSResponder.insertBacktab(_:)): return "tab"
        case #selector(NSResponder.scrollPageUp(_:)), #selector(NSResponder.pageUp(_:)): return "pageUp"
        case #selector(NSResponder.scrollPageDown(_:)), #selector(NSResponder.pageDown(_:)): return "pageDown"
        case #selector(NSResponder.cancelOperation(_:)): return "escape"
        default: return event.flatMap { $0.keyCode == 53 ? "escape" : shortcutKeyName($0) }
        }
    }

    func announceLayoutChange(focusingFirst: Bool = false) {
        DispatchQueue.main.async { [weak self] in
            guard let self else { return }
            guard focusingFirst else { return NSAccessibility.post(element: self, notification: .layoutChanged) }
            guard self.window?.isVisible == true, let first = self.accessibilityChildren()?.first else { return }
            NSAccessibility.post(element: self, notification: .layoutChanged, userInfo: [.uiElements: [first]])
        }
    }
}

public extension LoomDocumentModal.Region {
    init(host: LoomHost, rect: CGRect, cornerRadius: CGFloat = 0, onHold: ((Bool) -> Void)? = nil, landing: (() -> LoomHostLayer?)? = nil) {
        self.init(view: host as! NSView, rect: rect, cornerRadius: cornerRadius, onHold: onHold, landingLayer: landing.map { layer in { layer() as? CALayer } })
    }
}

public enum LoomFieldCommand: Equatable {
    case cancel, deleteBackward, submit

    init?(_ selector: Selector) {
        switch selector {
        case #selector(NSResponder.cancelOperation(_:)): self = .cancel
        case #selector(NSResponder.deleteBackward(_:)): self = .deleteBackward
        case #selector(NSResponder.insertNewline(_:)): self = .submit
        default: return nil
        }
    }
}

extension LoomView {
    func makeChildDocumentHost(drawsOutsideFrame: Bool) -> LoomHost {
        let view = NSView()
        frame = view.bounds
        autoresizingMask = [.width, .height]
        view.addSubview(self)
        if drawsOutsideFrame, #available(macOS 14.0, *) {
            view.clipsToBounds = false
            clipsToBounds = false
        }
        return view
    }
}

extension LoomNativeControl {
    func removeHostedView() { view.removeFromSuperview() }
}

public protocol LoomHostProvider: LoomNativeControl {
    var nativeHost: LoomHost { get }
}

public extension LoomHostProvider {
    var view: NSView { nativeHost as! NSView }
}

public protocol LoomFocusProvider: LoomNativeTextInput {
    var focusTarget: LoomFocusTarget? { get }
}

public extension LoomFocusProvider {
    var responder: NSResponder? { focusTarget as? NSResponder }
}

public protocol LoomLayerProvider: LoomHostedLayer {
    var nativeContent: LoomHostLayer { get }
    func attached(to host: LoomHost?)
}

public extension LoomLayerProvider {
    var layer: CALayer { nativeContent as! CALayer }
    func hosted(in view: NSView?) { attached(to: view) }
    func attached(to host: LoomHost?) {}
}

public extension LoomInlineMedia where Self: LoomLayerProvider {
    func hosted(in view: NSView?) { attached(to: view) }
}

extension LoomSpinnerBinding {
    public static var presentToast: ((NSWindow, Bool, @escaping () -> Void) -> (() -> Void)?)?
}

public extension LoomHostedArtwork {
    var host: NSView? { attachedHost?.appKitView }
}

public extension LoomHostedControl {
    var view: NSView {
        get { nativeHost as! NSView }
        set { nativeHost = newValue }
    }
}
