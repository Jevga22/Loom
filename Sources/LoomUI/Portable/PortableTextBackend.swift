#if LOOM_PORTABLE
import Foundation
import LoomCore
import LoomGeometry

public enum LoomLabelAlignment: Int {
    case left, right, center, justified, natural

    var text: LoomTextAlignment {
        switch self {
        case .left, .justified: return .leading
        case .right: return .trailing
        case .center: return .center
        case .natural: return .natural
        }
    }
}

public enum LoomLabelLineBreak: Int {
    case byWordWrapping, byCharWrapping, byClipping, byTruncatingHead, byTruncatingTail, byTruncatingMiddle
}

public struct LoomLabelAttachment {}

extension LoomCoreTextBackend {
    static let alignmentKey = NSAttributedString.Key("LoomAlignment")
    static let hostLayoutVouchedKeys: Set<String> = []
    #if canImport(CoreText)
    static let colorKey = NSAttributedString.Key("CTForegroundColor")
    #else
    static let colorKey = NSAttributedString.Key.foregroundColor
    #endif
    static var storedColorKey: NSAttributedString.Key { colorKey }

    static func storedColor(_ value: Any?) -> LoomColor? { LoomColor.attribute(value) }

    public static func line(_ text: String, font: LoomFont? = nil, ink: LoomColor? = nil, kern: CGFloat? = nil, fromContext: Bool = false) -> LoomShapedLine {
        Label(text, font: font ?? .systemFont(ofSize: 12), color: fromContext ? nil : ink, kern: kern).line
    }

    static func shapeRequest(_ key: LayoutKey, attributed: LoomSpanShaper.Attributed, theme: LoomTheme) -> (shaped: Shaped, boxes: [TextQuote], hasParagraphEmojis: Bool)? {
        let request = key.request, label = Label(input: attributed.source), lineLimit = request.lineLimit == 0 ? nil : request.lineLimit
        if !request.text.rich.quotes.isEmpty { return shapeQuotes(key, label: label, theme: theme) }
        if request.lineMode == .textView {
            guard let shaped = shapeTextView(label, width: request.maxWidth, lineLimit: lineLimit, alignment: request.alignment,
                                             truncation: Self.truncation(request.truncation),
                                             embedded: attributed.emojis.map(\.range), pixelScale: request.pixelScale) else { return nil }
            return (shaped, [], true)
        }
        guard let stacked = label.stacked(width: request.maxWidth, lineLimit: lineLimit, alignment: request.alignment,
                                          truncation: Self.truncation(request.truncation), mode: request.lineMode,
                                          wrapsBeforeTruncating: request.wrapsBeforeTruncating) else { return nil }
        return (stacked, [], false)
    }
}

extension LoomCoreTextBackend.Label {
    public var size: CGSize { stacked(width: .greatestFiniteMagnitude)?.size ?? .zero }
    public var typesetter: LoomTypesetter.Breaker { breaker }
}

extension LoomCoreTextBackend.Label.Span {
    func fields(fallback: LoomColor?, usesDefault: Bool) -> [NSAttributedString.Key: Any] {
        var fields: [NSAttributedString.Key: Any] = [:]
        fields[.font] = font
        fields[LoomCoreTextBackend.colorKey] = inkFromContext ? nil : color ?? fallback ?? (usesDefault ? .black : nil)
        fields[.init("LoomSpanIdentity")] = identity
        fields[LoomCoreTextBackend.alignmentKey] = alignment?.rawValue
        fields[.underlineStyle] = underline ? 1 : underlineStyle
        fields[.strikethroughStyle] = strikethrough ? 1 : strikeStyle
        fields[.backgroundColor] = background
        fields[.baselineOffset] = baseline
        fields[.link] = (linkValue ?? link).map(LoomAttributeValue.stored)
        fields[LoomTypesetter.spacerKey] = spacer.flatMap(LoomTypesetter.field)
        fields[.kern] = kern.map(Double.init)
        return fields
    }
}
#endif
