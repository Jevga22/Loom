import AppKit

public enum AssistantContextZone: String, Equatable, Hashable, CaseIterable {
    case editor
    case previewElement
    case sidebarPlugin
    case testResult
    case loomScreen
    case settings
    case chat
    case window

    public var defaultSymbol: String {
        switch self {
        case .editor: return "doc.text"
        case .previewElement: return "viewfinder"
        case .sidebarPlugin: return "puzzlepiece.extension"
        case .testResult: return "checkmark.diamond"
        case .loomScreen: return "rectangle.stack"
        case .settings: return "gearshape"
        case .chat: return "bubble.left"
        case .window: return "macwindow"
        }
    }

    public var placeTitle: String {
        switch self {
        case .editor: return "Loom Editor"
        case .previewElement: return "Loom Preview"
        case .sidebarPlugin: return "Loom Plugin"
        case .testResult: return "Loom Tests"
        case .loomScreen: return "Loom Screen"
        case .settings: return "Settings"
        case .chat: return "Chat"
        case .window: return "Window"
        }
    }
}

public struct AssistantDropTarget {
    public let id: String
    public let zone: AssistantContextZone
    public let chipLabel: String
    public let title: String
    public let symbol: String
    public let highlightRectInWindow: NSRect
    public let cornerRadius: CGFloat
    public weak var view: NSView?
    public weak var window: NSWindow?
    public let conversationKey: String?
    public let contextSummary: () -> String?
    public let metadata: [String: String]

    public var chipTitle: String {
        "Working with: \(chipLabel)"
    }

    public var highlightRectInScreen: NSRect? {
        guard let window, !highlightRectInWindow.isEmpty else { return nil }
        return window.convertToScreen(highlightRectInWindow)
    }

    public init(
        id: String,
        zone: AssistantContextZone,
        chipLabel: String,
        title: String,
        symbol: String? = nil,
        highlightRectInWindow: NSRect,
        cornerRadius: CGFloat = 10,
        view: NSView?,
        window: NSWindow? = nil,
        conversationKey: String? = nil,
        metadata: [String: String] = [:],
        contextSummary: @escaping () -> String?
    ) {
        self.id = id
        self.zone = zone
        self.chipLabel = chipLabel
        self.title = title
        self.symbol = symbol ?? zone.defaultSymbol
        self.highlightRectInWindow = highlightRectInWindow
        self.cornerRadius = cornerRadius
        self.view = view
        self.window = window ?? view?.window
        self.conversationKey = conversationKey
        self.metadata = metadata
        self.contextSummary = contextSummary
    }
}

public protocol AssistantContextProviding: AnyObject {
    func assistantContextTarget(atWindowPoint point: NSPoint) -> AssistantDropTarget?
    func assistantDefaultContextTarget() -> AssistantDropTarget?
}

public extension AssistantContextProviding {
    func assistantDefaultContextTarget() -> AssistantDropTarget? {
        nil
    }
}

public final class AssistantContextAttachmentBox: NSObject {
    weak var provider: (any AssistantContextProviding)?

    init(_ provider: any AssistantContextProviding) {
        self.provider = provider
    }
}

private var assistantContextProviderAssociationKey: UInt8 = 0

public extension NSView {
    var assistantContextProvider: (any AssistantContextProviding)? {
        get {
            (objc_getAssociatedObject(self, &assistantContextProviderAssociationKey) as? AssistantContextAttachmentBox)?.provider
        }
        set {
            objc_setAssociatedObject(
                self,
                &assistantContextProviderAssociationKey,
                newValue.map(AssistantContextAttachmentBox.init),
                .OBJC_ASSOCIATION_RETAIN_NONATOMIC
            )
        }
    }
}

public enum AssistantContextResolver {
    public static var windowProviders: [(NSWindow, NSPoint) -> AssistantDropTarget?] = []

    public static func resolve(in window: NSWindow, atWindowPoint point: NSPoint) -> AssistantDropTarget? {
        if let content = window.contentView {
            let hitPoint = content.superview.map { $0.convert(point, from: nil) } ?? content.convert(point, from: nil)
            var current = content.hitTest(hitPoint)
            while let view = current {
                if let provider = view as? AssistantContextProviding,
                   let target = provider.assistantContextTarget(atWindowPoint: point) {
                    return target
                }
                if let attached = view.assistantContextProvider,
                   let target = attached.assistantContextTarget(atWindowPoint: point) {
                    return target
                }
                if let responder = view.nextResponder as? AssistantContextProviding,
                   let target = responder.assistantContextTarget(atWindowPoint: point) {
                    return target
                }
                current = view.superview
            }
            if let target = resolveInSubtree(content, atWindowPoint: point) {
                return target
            }
        }
        if let provider = window as? AssistantContextProviding,
           let target = provider.assistantContextTarget(atWindowPoint: point) {
            return target
        }
        if let provider = window.windowController as? AssistantContextProviding,
           let target = provider.assistantContextTarget(atWindowPoint: point) {
            return target
        }
        if let provider = window.contentViewController as? AssistantContextProviding,
           let target = provider.assistantContextTarget(atWindowPoint: point) {
            return target
        }
        if let content = window.contentView, let provider = content as? AssistantContextProviding,
           let target = provider.assistantContextTarget(atWindowPoint: point) {
            return target
        }
        for provider in windowProviders {
            if let target = provider(window, point) {
                return target
            }
        }
        return nil
    }

    private static func resolveInSubtree(_ view: NSView, atWindowPoint point: NSPoint) -> AssistantDropTarget? {
        guard !view.isHidden, view.alphaValue > 0.01 else { return nil }
        let local = view.convert(point, from: nil)
        guard view.bounds.contains(local) else { return nil }
        for child in view.subviews.reversed() {
            if let found = resolveInSubtree(child, atWindowPoint: point) {
                return found
            }
        }
        if let provider = view as? AssistantContextProviding,
           let target = provider.assistantContextTarget(atWindowPoint: point) {
            return target
        }
        if let attached = view.assistantContextProvider,
           let target = attached.assistantContextTarget(atWindowPoint: point) {
            return target
        }
        return nil
    }
}

public struct LoomScreenReport {
    public struct ItemRef: Equatable {
        public let container: Int64
        public let group: Int32
        public let id: Int32

        public init(container: Int64, group: Int32, id: Int32) {
            self.container = container
            self.group = group
            self.id = id
        }
    }

    public var kind: String
    public var title: String?
    public var subjectId: Int64?
    public var visibleItems: [ItemRef]
    public var visibleText: [String]

    public init(kind: String, title: String? = nil, subjectId: Int64? = nil, visibleItems: [ItemRef] = [], visibleText: [String] = []) {
        self.kind = kind
        self.title = title
        self.subjectId = subjectId
        self.visibleItems = visibleItems
        self.visibleText = visibleText
    }

    public static func kind(of controller: AnyObject) -> String {
        let name = String(describing: type(of: controller)).components(separatedBy: "<").first ?? "screen"
        var words: [String] = []
        var current = ""
        for character in name.replacingOccurrences(of: "LoomScreenHost", with: "").replacingOccurrences(of: "Controller", with: "") {
            if character.isUppercase, !current.isEmpty, current.last?.isUppercase == false {
                words.append(current)
                current = ""
            }
            current.append(character)
        }
        words.append(current)
        return words.filter { !$0.isEmpty }.joined(separator: "_").lowercased()
    }

    static func isSecureInput(_ view: NSView) -> Bool {
        if view is NSSecureTextField {
            return true
        }
        if let field = view as? NSTextField, field.cell is NSSecureTextFieldCell {
            return true
        }
        if let input = view as? NSTextView, let owner = input.delegate as? NSView, owner !== input, isSecureInput(owner) {
            return true
        }
        return view.accessibilitySubrole() == .secureTextField
    }

    public static func visibleTexts(in root: NSView, skipping: [NSView] = [], limit: Int = 120) -> [String] {
        var result: [String] = []
        var seen = Set<String>()
        func walk(_ view: NSView) {
            guard result.count < limit, !view.isHidden, view.alphaValue > 0.01, !skipping.contains(where: { $0 === view }), view.convert(view.bounds, to: root).intersects(root.bounds) else {
                return
            }
            guard !isSecureInput(view) else {
                return
            }
            var text: String?
            if let label = view as? LoomAttributedText {
                text = label.displayedText
            } else if let loom = view as? LoomView, loom.trust == .app,
                      let state = loom.runtime.document.meta["agentVisibleTextState"]?.asString {
                text = loom.runtime.value(of: state)?.asString
            } else if let field = view as? NSTextField {
                text = field.stringValue
            } else if let input = view as? NSTextView {
                text = input.string
            }
            if let text = text?.trimmingCharacters(in: .whitespacesAndNewlines), !text.isEmpty, seen.insert(text).inserted {
                result.append(String(text.prefix(400)))
            }
            view.subviews.forEach(walk)
        }
        walk(root)
        return result
    }
}
