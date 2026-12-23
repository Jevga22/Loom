import Foundation
import LoomCore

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

public enum EditorDesignPalette {
    public struct ColorValue: Equatable, Sendable {
        public let hex: UInt32
        public let alpha: Double

        public init(_ hex: UInt32, alpha: Double = 1) {
            self.hex = hex
            self.alpha = alpha
        }
    }

    public static func chromeBackground(dark: Bool) -> ColorValue { dark ? ColorValue(0x18222D) : ColorValue(0xFFFFFF) }
    public static func sidebarBackground(dark: Bool) -> ColorValue { dark ? ColorValue(0x141E28) : ColorValue(0xF7F7F8) }
    public static func sidebarTint(dark: Bool) -> ColorValue { dark ? ColorValue(0x141E28, alpha: 0.78) : ColorValue(0xF7F7F8, alpha: 0.76) }
    public static func editorBackground(dark: Bool) -> ColorValue { dark ? ColorValue(0x18222D) : ColorValue(0xFFFFFF) }
    public static func gutterBackground(dark: Bool) -> ColorValue { dark ? ColorValue(0x141D27) : ColorValue(0xFAFAFA) }
    public static func canvasBackground(dark: Bool) -> ColorValue { dark ? ColorValue(0x101820) : ColorValue(0xF4F4F4) }
    public static func surface(dark: Bool) -> ColorValue { dark ? ColorValue(0x213040) : ColorValue(0xEFEFF1) }
    public static func surfaceStrong(dark: Bool) -> ColorValue { dark ? ColorValue(0x2A3C50) : ColorValue(0xE5E5EA) }
    public static func card(dark: Bool) -> ColorValue { dark ? ColorValue(0x1D2936) : ColorValue(0xFFFFFF) }
    public static func separator(dark: Bool) -> ColorValue { dark ? ColorValue(0x213040) : ColorValue(0xEAEAEA) }
    public static func accent(dark: Bool) -> ColorValue { dark ? ColorValue(0x2EA6FF) : ColorValue(0x2481CC) }
    public static func listSelection(dark: Bool) -> ColorValue { dark ? ColorValue(0x3B6BA5) : ColorValue(0x4C91C7) }
    public static func listSelectionText(dark: Bool) -> ColorValue { ColorValue(0xFFFFFF) }
    public static func listHover(dark: Bool) -> ColorValue { dark ? ColorValue(0xFFFFFF, alpha: 0.06) : ColorValue(0x000000, alpha: 0.045) }
    public static func sectionHeader(dark: Bool) -> ColorValue { dark ? ColorValue(0x7E97B0) : ColorValue(0x707579) }
    public static func text(dark: Bool) -> ColorValue { dark ? ColorValue(0xFFFFFF) : ColorValue(0x000000) }
    public static func secondary(dark: Bool) -> ColorValue { dark ? ColorValue(0xB1C3D5) : ColorValue(0x707579) }
    public static func muted(dark: Bool) -> ColorValue { dark ? ColorValue(0x7A90A6) : ColorValue(0x999999) }
    public static func currentLine(dark: Bool) -> ColorValue { dark ? ColorValue(0x2EA6FF, alpha: 0.09) : ColorValue(0x2481CC, alpha: 0.055) }
    public static func bracketFill(dark: Bool) -> ColorValue { dark ? ColorValue(0x2EA6FF, alpha: 0.22) : ColorValue(0x2481CC, alpha: 0.16) }
    public static func bracketBorder(dark: Bool) -> ColorValue { dark ? ColorValue(0x52B8FF, alpha: 0.62) : ColorValue(0x2481CC, alpha: 0.48) }
    public static func error(dark: Bool) -> ColorValue { dark ? ColorValue(0xEF5B5B) : ColorValue(0xFF3B30) }
    public static func warning(dark: Bool) -> ColorValue { dark ? ColorValue(0xFFB020) : ColorValue(0xD97706) }
    public static func success(dark: Bool) -> ColorValue { dark ? ColorValue(0x49AD51) : ColorValue(0x239B56) }

    public static func chromeColors(dark: Bool) -> [String: ColorValue] {
        if dark {
            return [
                "text": ColorValue(0xFFFFFF),
                "secondary": ColorValue(0xB1C3D5),
                "muted": ColorValue(0x7A90A6),
                "accent": ColorValue(0x2EA6FF),
                "accentText": ColorValue(0xFFFFFF),
                "accentSoft": ColorValue(0x2EA6FF, alpha: 0.18),
                "listSelection": ColorValue(0x3B6BA5),
                "background": ColorValue(0x18222D),
                "editorBg": ColorValue(0x18222D),
                "groupedBackground": ColorValue(0x101820),
                "surface": ColorValue(0x213040),
                "surfaceStrong": ColorValue(0x2A3C50),
                "card": ColorValue(0x1D2936),
                "separator": ColorValue(0x213040),
                "red": ColorValue(0xEF5B5B),
                "redSoft": ColorValue(0xEF5B5B, alpha: 0.16),
                "green": ColorValue(0x49AD51),
                "greenSoft": ColorValue(0x49AD51, alpha: 0.16),
                "orange": ColorValue(0xFFB020),
                "orangeSoft": ColorValue(0xFFB020, alpha: 0.16),
                "blue": ColorValue(0x2EA6FF),
                "yellow": ColorValue(0xFFD60A),
                "purple": ColorValue(0xC099FF),
                "purpleSoft": ColorValue(0xC099FF, alpha: 0.16),
                "pink": ColorValue(0xF472B6),
                "gray": ColorValue(0x8E9BB0),
                "teal": ColorValue(0x40C8E0),
                "indigo": ColorValue(0x7C83FF),
                "white": ColorValue(0xFFFFFF),
                "black": ColorValue(0x000000),
                "clear": ColorValue(0, alpha: 0),
                "track": ColorValue(0x2A3C50),
                "overlay": ColorValue(0x000000, alpha: 0.55),
            ]
        }
        return [
            "text": ColorValue(0x000000),
            "secondary": ColorValue(0x707579),
            "muted": ColorValue(0x999999),
            "accent": ColorValue(0x2481CC),
            "accentText": ColorValue(0xFFFFFF),
            "accentSoft": ColorValue(0x2481CC, alpha: 0.12),
            "listSelection": ColorValue(0x4C91C7),
            "background": ColorValue(0xFFFFFF),
            "editorBg": ColorValue(0xFFFFFF),
            "groupedBackground": ColorValue(0xF4F4F4),
            "surface": ColorValue(0xEFEFF1),
            "surfaceStrong": ColorValue(0xE5E5EA),
            "card": ColorValue(0xFFFFFF),
            "separator": ColorValue(0xEAEAEA),
            "red": ColorValue(0xFF3B30),
            "redSoft": ColorValue(0xFF3B30, alpha: 0.12),
            "green": ColorValue(0x239B56),
            "greenSoft": ColorValue(0x239B56, alpha: 0.13),
            "orange": ColorValue(0xD97706),
            "orangeSoft": ColorValue(0xD97706, alpha: 0.13),
            "blue": ColorValue(0x2481CC),
            "yellow": ColorValue(0xEAB308),
            "purple": ColorValue(0x7C3AED),
            "purpleSoft": ColorValue(0x7C3AED, alpha: 0.12),
            "pink": ColorValue(0xDB2777),
            "gray": ColorValue(0x707579),
            "teal": ColorValue(0x0E7490),
            "indigo": ColorValue(0x4F46E5),
            "white": ColorValue(0xFFFFFF),
            "black": ColorValue(0x000000),
            "clear": ColorValue(0, alpha: 0),
            "track": ColorValue(0xE5E5EA),
            "overlay": ColorValue(0x000000, alpha: 0.35),
        ]
    }

    public static func parseHex(_ string: String) -> ColorValue? {
        guard string.hasPrefix("#") else { return nil }
        let hex = string.dropFirst()
        guard hex.count == 6 || hex.count == 8, let value = UInt32(hex, radix: 16) else { return nil }
        if hex.count == 6 {
            return ColorValue(value)
        }
        return ColorValue(value >> 8, alpha: Double(value & 0xff) / 255)
    }

    public static func formatHex(red: Double, green: Double, blue: Double, alpha: Double = 1) -> String {
        let r = Int(round(min(1, max(0, red)) * 255))
        let g = Int(round(min(1, max(0, green)) * 255))
        let b = Int(round(min(1, max(0, blue)) * 255))
        if alpha < 0.995 {
            return String(format: "#%02X%02X%02X (%d%%)", r, g, b, Int(round(alpha * 100)))
        }
        return String(format: "#%02X%02X%02X", r, g, b)
    }
}
