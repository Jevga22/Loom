import AppKit
import LoomCore
@_spi(LoomTools) import LoomUI

final class HairlineSeparatorView: NSView {
    override init(frame frameRect: NSRect) {
        super.init(frame: frameRect)
        wantsLayer = true
        applyColor()
    }

    required init?(coder: NSCoder) { fatalError() }

    @available(macOS 10.14, *)
    override func viewDidChangeEffectiveAppearance() {
        super.viewDidChangeEffectiveAppearance()
        applyColor()
    }

    private func applyColor() {
        let dark = effectiveAppearance.loomIsDark
        layer?.backgroundColor = EditorDesign.separator(dark: dark).cgColor
    }
}

final class EmptyHintView: NSView {
    private let iconView = NSImageView()
    private let titleLabel: NSTextField
    private let subtitleLabel: NSTextField

    init(icon: String, title: String, subtitle: String) {
        titleLabel = NSTextField(labelWithString: title)
        subtitleLabel = NSTextField(wrappingLabelWithString: subtitle)
        super.init(frame: .zero)
        wantsLayer = true
        if let sym = EditorDesign.symbolImage(icon, pointSize: 22, weight: .regular) {
            iconView.image = sym
            if #available(macOS 10.14, *) { iconView.contentTintColor = .tertiaryLabelColor }
        }
        titleLabel.font = NSFont.systemFont(ofSize: 13, weight: .semibold)
        titleLabel.textColor = .labelColor
        titleLabel.alignment = .center
        subtitleLabel.font = NSFont.systemFont(ofSize: 11.5)
        subtitleLabel.textColor = .secondaryLabelColor
        subtitleLabel.alignment = .center
        let stack = NSStackView(views: [iconView, titleLabel, subtitleLabel])
        stack.orientation = .vertical
        stack.alignment = .centerX
        stack.spacing = 6
        stack.translatesAutoresizingMaskIntoConstraints = false
        addSubview(stack)
        NSLayoutConstraint.activate([
            stack.centerXAnchor.constraint(equalTo: centerXAnchor),
            stack.centerYAnchor.constraint(equalTo: centerYAnchor),
            stack.leadingAnchor.constraint(greaterThanOrEqualTo: leadingAnchor, constant: 24),
            stack.trailingAnchor.constraint(lessThanOrEqualTo: trailingAnchor, constant: -24),
        ])
        applyColor()
    }

    required init?(coder: NSCoder) { fatalError() }

    @available(macOS 10.14, *)
    override func viewDidChangeEffectiveAppearance() {
        super.viewDidChangeEffectiveAppearance()
        applyColor()
    }

    private func applyColor() {
        let dark = effectiveAppearance.loomIsDark
        layer?.backgroundColor = EditorDesign.editorBackground(dark: dark).cgColor
    }
}

public enum LoomEditorWindow {
    private static var windows: [NSWindow] = []

    @discardableResult
    public static func present(_ config: LoomEditorConfiguration) -> NSWindow {
        let editor = LoomEditorView(config)
        let window = NSWindow(contentRect: editor.frame, styleMask: [.titled, .closable, .resizable, .miniaturizable, .fullSizeContentView], backing: .buffered, defer: false)
        LoomEditorWindowStyle.configure(window)
        window.title = "Loom · \(config.title)"
        window.isReleasedWhenClosed = false
        window.collectionBehavior.insert(.fullScreenPrimary)
        window.contentMinSize = NSSize(width: 900, height: 520)
        window.contentView = editor
        window.setFrameAutosaveName("LoomEditor")
        window.center()
        window.makeKeyAndOrderFront(nil)
        windows.removeAll { !$0.isVisible }
        windows.append(window)
        let observer = WindowCloseObserver(window: window) {
            editor.releasePreviewRuntime()
            windows.removeAll { !$0.isVisible }
        }
        objc_setAssociatedObject(window, &WindowCloseObserver.key, observer, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
        return window
    }

    public static func runApplication(presenting present: () -> Void) {
        let app = NSApplication.shared
        app.setActivationPolicy(.regular)
        present()
        app.activate(ignoringOtherApps: true)
        NotificationCenter.default.addObserver(forName: NSWindow.willCloseNotification, object: nil, queue: .main) { _ in
            DispatchQueue.main.async { if !NSApp.windows.contains(where: { $0.isVisible }) { exit(0) } }
        }
        app.run()
    }
}

final class WindowCloseObserver: NSObject {
    static var key = 0
    private var token: NSObjectProtocol?

    init(window: NSWindow, onClose: @escaping () -> Void) {
        super.init()
        token = NotificationCenter.default.addObserver(forName: NSWindow.willCloseNotification, object: window, queue: .main) { [weak self, weak window] _ in
            if let token = self?.token { NotificationCenter.default.removeObserver(token) }
            self?.token = nil
            onClose()
            window?.contentView = nil
        }
    }

    deinit {
        if let token { NotificationCenter.default.removeObserver(token) }
    }
}

extension Value {
    func literalPrefix(_ limit: Int) -> String {
        guard limit > 0 else { return "" }
        switch self {
        case .list, .record: break
        default: return String(literal.prefix(limit))
        }
        var text = ""
        var remaining = limit

        func append(_ fragment: String) {
            var end = fragment.startIndex
            while remaining > 0, end != fragment.endIndex {
                fragment.formIndex(after: &end)
                remaining -= 1
            }
            text.append(contentsOf: fragment[..<end])
        }

        func visit(_ value: Value) {
            switch value {
            case let .list(items):
                append("[")
                for (index, item) in items.enumerated() {
                    if index != 0 { append(", ") }
                    guard remaining > 0 else { return }
                    visit(item)
                }
                append("]")
            case let .record(record) where !record.isEmpty:
                append("[")
                guard remaining > 0 else { return }
                for (index, field) in record.sorted(by: { $0.key < $1.key }).enumerated() {
                    if index != 0 { append(", ") }
                    guard remaining > 0 else { return }
                    append("\(Value.string(field.key).literal): ")
                    guard remaining > 0 else { return }
                    visit(field.value)
                }
                append("]")
            default:
                append(value.literal)
            }
        }

        visit(self)
        return text
    }
}

extension LoomEditorWindowStyle {
    public static func configure(_ window: NSWindow) {
        window.styleMask.insert(.fullSizeContentView)
        window.titleVisibility = .hidden
        window.titlebarAppearsTransparent = true
        window.isMovableByWindowBackground = false
        window.colorSpace = .sRGB
        if #available(macOS 11.0, *) {
            window.toolbarStyle = .unified
            if window.toolbar == nil {
                let toolbar = NSToolbar(identifier: NSToolbar.Identifier("LoomUnifiedHeader"))
                toolbar.showsBaselineSeparator = false
                toolbar.displayMode = .iconOnly
                window.toolbar = toolbar
            }
        }
    }
}

struct EditorDesign {
    static let sRGBColorSpace: CGColorSpace = CGColorSpace(name: CGColorSpace.sRGB) ?? CGColorSpaceCreateDeviceRGB()

    static func color(_ hex: UInt32, alpha: CGFloat = 1) -> NSColor {
        NSColor(srgbRed: CGFloat((hex >> 16) & 0xff) / 255,
                green: CGFloat((hex >> 8) & 0xff) / 255,
                blue: CGFloat(hex & 0xff) / 255,
                alpha: alpha)
    }

    static func chromeBackground(dark: Bool) -> NSColor { dark ? color(0x18222D) : color(0xFFFFFF) }
    static func sidebarBackground(dark: Bool) -> NSColor { dark ? color(0x141E28) : color(0xF7F7F8) }
    static func sidebarTint(dark: Bool) -> NSColor { dark ? color(0x141E28, alpha: 0.78) : color(0xF7F7F8, alpha: 0.76) }
    static func editorBackground(dark: Bool) -> NSColor { dark ? color(0x18222D) : color(0xFFFFFF) }
    static func gutterBackground(dark: Bool) -> NSColor { dark ? color(0x141D27) : color(0xFAFAFA) }
    static func canvasBackground(dark: Bool) -> NSColor { dark ? color(0x101820) : color(0xF4F4F4) }
    static func surface(dark: Bool) -> NSColor { dark ? color(0x213040) : color(0xEFEFF1) }
    static func surfaceStrong(dark: Bool) -> NSColor { dark ? color(0x2A3C50) : color(0xE5E5EA) }
    static func card(dark: Bool) -> NSColor { dark ? color(0x1D2936) : color(0xFFFFFF) }
    static func separator(dark: Bool) -> NSColor { dark ? color(0x213040) : color(0xEAEAEA) }
    static func accent(dark: Bool) -> NSColor { dark ? color(0x2EA6FF) : color(0x2481CC) }
    static func listSelection(dark: Bool) -> NSColor { dark ? color(0x3B6BA5) : color(0x4C91C7) }
    static func listSelectionText(dark: Bool) -> NSColor { color(0xFFFFFF) }
    static func listHover(dark: Bool) -> NSColor { dark ? color(0xFFFFFF, alpha: 0.06) : color(0x000000, alpha: 0.045) }
    static func sectionHeader(dark: Bool) -> NSColor { dark ? color(0x7E97B0) : color(0x707579) }
    static func text(dark: Bool) -> NSColor { dark ? color(0xFFFFFF) : color(0x000000) }
    static func secondary(dark: Bool) -> NSColor { dark ? color(0xB1C3D5) : color(0x707579) }
    static func muted(dark: Bool) -> NSColor { dark ? color(0x7A90A6) : color(0x999999) }
    static func currentLine(dark: Bool) -> NSColor { dark ? color(0x2EA6FF, alpha: 0.09) : color(0x2481CC, alpha: 0.055) }
    static func bracketFill(dark: Bool) -> NSColor { dark ? color(0x2EA6FF, alpha: 0.22) : color(0x2481CC, alpha: 0.16) }
    static func bracketBorder(dark: Bool) -> NSColor { dark ? color(0x52B8FF, alpha: 0.62) : color(0x2481CC, alpha: 0.48) }
    static func error(dark: Bool) -> NSColor { dark ? color(0xEF5B5B) : color(0xFF3B30) }
    static func warning(dark: Bool) -> NSColor { dark ? color(0xFFB020) : color(0xD97706) }
    static func success(dark: Bool) -> NSColor { dark ? color(0x49AD51) : color(0x239B56) }

    static func symbolImage(_ name: String, pointSize: CGFloat = 13, weight: NSFont.Weight = .medium) -> NSImage? {
        guard #available(macOS 11.0, *) else { return nil }
        let config = NSImage.SymbolConfiguration(pointSize: pointSize, weight: weight)
        let image = NSImage(systemSymbolName: name, accessibilityDescription: nil)?.withSymbolConfiguration(config)
        image?.isTemplate = true
        return image
    }

    static func renderedSymbolCGImage(_ name: String, pointSize: CGFloat, weight: NSFont.Weight, color: NSColor, canvasSize: NSSize) -> CGImage {
        let scale: CGFloat = 2
        let pw = max(2, Int((canvasSize.width * scale).rounded()))
        let ph = max(2, Int((canvasSize.height * scale).rounded()))
        guard let ctx = CGContext(
            data: nil,
            width: pw,
            height: ph,
            bitsPerComponent: 8,
            bytesPerRow: 0,
            space: sRGBColorSpace,
            bitmapInfo: CGImageAlphaInfo.premultipliedFirst.rawValue | CGBitmapInfo.byteOrder32Little.rawValue
        ) else {
            preconditionFailure("failed to allocate sRGB symbol bitmap context")
        }
        let graphics = NSGraphicsContext(cgContext: ctx, flipped: false)
        NSGraphicsContext.saveGraphicsState()
        NSGraphicsContext.current = graphics
        ctx.scaleBy(x: scale, y: scale)
        if let image = symbolImage(name, pointSize: pointSize, weight: weight) {
            let drawRect = NSRect(
                x: ((canvasSize.width - image.size.width) / 2).rounded(),
                y: ((canvasSize.height - image.size.height) / 2).rounded(),
                width: image.size.width,
                height: image.size.height
            )
            image.draw(in: drawRect)
            color.set()
            NSRect(origin: .zero, size: canvasSize).fill(using: .sourceIn)
        }
        NSGraphicsContext.restoreGraphicsState()
        guard let rendered = ctx.makeImage() else {
            preconditionFailure("failed to materialize sRGB symbol image")
        }
        return rendered
    }

    static func searchStyle(dark: Bool) -> LoomSearchField.Style {
        let iconTint = muted(dark: dark)
        return LoomSearchField.Style(
            background: surface(dark: dark).cgColor,
            searchImage: renderedSymbolCGImage("magnifyingglass", pointSize: 12.5, weight: .medium, color: iconTint, canvasSize: NSSize(width: 16, height: 16)),
            clearImage: renderedSymbolCGImage("xmark.circle.fill", pointSize: 13, weight: .medium, color: iconTint, canvasSize: NSSize(width: 16, height: 16)),
            placeholder: "Search",
            textColor: text(dark: dark).cgColor,
            placeholderColor: muted(dark: dark).cgColor,
            font: .systemFont(ofSize: 13, weight: .regular),
            cornerRadius: 15
        )
    }

    static func chromeTheme(dark: Bool) -> LoomTheme {
        if dark {
            return LoomTheme(colors: [
                "text": LoomTheme.rgb(0xFFFFFF),
                "secondary": LoomTheme.rgb(0xB1C3D5),
                "muted": LoomTheme.rgb(0x7A90A6),
                "accent": LoomTheme.rgb(0x2EA6FF),
                "accentText": LoomTheme.rgb(0xFFFFFF),
                "accentSoft": LoomTheme.rgb(0x2EA6FF, 0.18),
                "listSelection": LoomTheme.rgb(0x3B6BA5),
                "background": LoomTheme.rgb(0x18222D),
                "editorBg": LoomTheme.rgb(0x18222D),
                "groupedBackground": LoomTheme.rgb(0x101820),
                "surface": LoomTheme.rgb(0x213040),
                "surfaceStrong": LoomTheme.rgb(0x2A3C50),
                "card": LoomTheme.rgb(0x1D2936),
                "separator": LoomTheme.rgb(0x213040),
                "red": LoomTheme.rgb(0xEF5B5B),
                "redSoft": LoomTheme.rgb(0xEF5B5B, 0.16),
                "green": LoomTheme.rgb(0x49AD51),
                "greenSoft": LoomTheme.rgb(0x49AD51, 0.16),
                "orange": LoomTheme.rgb(0xFFB020),
                "orangeSoft": LoomTheme.rgb(0xFFB020, 0.16),
                "blue": LoomTheme.rgb(0x2EA6FF),
                "yellow": LoomTheme.rgb(0xFFD60A),
                "purple": LoomTheme.rgb(0xC099FF),
                "purpleSoft": LoomTheme.rgb(0xC099FF, 0.16),
                "pink": LoomTheme.rgb(0xF472B6),
                "gray": LoomTheme.rgb(0x8E9BB0),
                "teal": LoomTheme.rgb(0x40C8E0),
                "indigo": LoomTheme.rgb(0x7C83FF),
                "white": LoomTheme.rgb(0xFFFFFF),
                "black": LoomTheme.rgb(0x000000),
                "clear": LoomTheme.rgb(0, 0),
                "track": LoomTheme.rgb(0x2A3C50),
                "overlay": LoomTheme.rgb(0x000000, 0.55),
            ], isDark: true)
        }
        return LoomTheme(colors: [
            "text": LoomTheme.rgb(0x000000),
            "secondary": LoomTheme.rgb(0x707579),
            "muted": LoomTheme.rgb(0x999999),
            "accent": LoomTheme.rgb(0x2481CC),
            "accentText": LoomTheme.rgb(0xFFFFFF),
            "accentSoft": LoomTheme.rgb(0x2481CC, 0.12),
            "listSelection": LoomTheme.rgb(0x4C91C7),
            "background": LoomTheme.rgb(0xFFFFFF),
            "editorBg": LoomTheme.rgb(0xFFFFFF),
            "groupedBackground": LoomTheme.rgb(0xF4F4F4),
            "surface": LoomTheme.rgb(0xEFEFF1),
            "surfaceStrong": LoomTheme.rgb(0xE5E5EA),
            "card": LoomTheme.rgb(0xFFFFFF),
            "separator": LoomTheme.rgb(0xEAEAEA),
            "red": LoomTheme.rgb(0xFF3B30),
            "redSoft": LoomTheme.rgb(0xFF3B30, 0.12),
            "green": LoomTheme.rgb(0x239B56),
            "greenSoft": LoomTheme.rgb(0x239B56, 0.13),
            "orange": LoomTheme.rgb(0xD97706),
            "orangeSoft": LoomTheme.rgb(0xD97706, 0.13),
            "blue": LoomTheme.rgb(0x2481CC),
            "yellow": LoomTheme.rgb(0xEAB308),
            "purple": LoomTheme.rgb(0x7C3AED),
            "purpleSoft": LoomTheme.rgb(0x7C3AED, 0.12),
            "pink": LoomTheme.rgb(0xDB2777),
            "gray": LoomTheme.rgb(0x707579),
            "teal": LoomTheme.rgb(0x0E7490),
            "indigo": LoomTheme.rgb(0x4F46E5),
            "white": LoomTheme.rgb(0xFFFFFF),
            "black": LoomTheme.rgb(0x000000),
            "clear": LoomTheme.rgb(0, 0),
            "track": LoomTheme.rgb(0xE5E5EA),
            "overlay": LoomTheme.rgb(0x000000, 0.35),
        ], isDark: false)
    }

    static func parseHexColor(_ string: String) -> NSColor? {
        guard string.hasPrefix("#") else { return nil }
        let hex = string.dropFirst()
        guard hex.count == 6 || hex.count == 8, let value = UInt32(hex, radix: 16) else { return nil }
        if hex.count == 6 {
            return color(value)
        }
        return color(value >> 8, alpha: CGFloat(value & 0xff) / 255)
    }

    static func hexString(_ color: CGColor) -> String {
        guard let rgb = color.converted(to: sRGBColorSpace, intent: .defaultIntent, options: nil),
              let comps = rgb.components, comps.count >= 3 else { return "" }
        let r = Int(round(min(1, max(0, comps[0])) * 255))
        let g = Int(round(min(1, max(0, comps[1])) * 255))
        let b = Int(round(min(1, max(0, comps[2])) * 255))
        let a = comps.count >= 4 ? comps[3] : 1
        if a < 0.995 {
            return String(format: "#%02X%02X%02X (%d%%)", r, g, b, Int(round(a * 100)))
        }
        return String(format: "#%02X%02X%02X", r, g, b)
    }
}
