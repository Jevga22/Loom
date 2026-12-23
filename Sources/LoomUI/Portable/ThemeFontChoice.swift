import Foundation
import LoomCore

extension LoomThemeFonts {
    enum Source: Equatable {
        case digits, monospaced, host, family
    }

    static func source(of spec: FontSpec) -> Source {
        if spec.digits == true { return .digits }
        if spec.monospaced == true { return .monospaced }
        return spec.designName == "app" ? .host : .family
    }

    static func design(of spec: FontSpec) -> String? {
        spec.designName.flatMap { $0 == "app" ? nil : $0 }
    }

    static func native<Font>(for spec: FontSpec, in fonts: [String: Font], size: (Font) -> CGFloat) -> Font? {
        guard let style = spec.style, spec.digits != true, spec.monospaced != true, spec.designName == nil, spec.featureSet == 0 else { return nil }
        if let weight = spec.weight, let variant = fonts["\(style).\(weight)"], spec.size.map({ $0 == size(variant) }) ?? true { return variant }
        guard let font = fonts[style], spec.size.map({ $0 == size(font) }) ?? true else { return nil }
        return font
    }

    static func faceName<Weight: Comparable>(_ family: String, styles: [(Weight, String)], weight: Weight, italic: Bool) -> String {
        let face = styles.last(where: { $0.0 <= weight })?.1 ?? "Regular"
        let suffix = italic ? (face == "Regular" ? "" : face) + "Italic" : face
        return suffix.isEmpty ? family : family + "-" + suffix
    }
}
