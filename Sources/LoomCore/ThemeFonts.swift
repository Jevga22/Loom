import Foundation

public enum LoomThemeFonts {
    public static let styles: [String: (CGFloat, String)] = [
        "largeTitle": (26, "bold"), "title": (20, "semibold"), "title2": (17, "semibold"), "headline": (15, "semibold"),
        "body": (13, "regular"), "callout": (12, "regular"), "subheadline": (12, "regular"), "caption": (11, "regular"), "footnote": (10, "regular"),
    ]

    public static func style(for spec: FontSpec, in styles: [String: (CGFloat, String)]) -> (size: CGFloat, weight: String) {
        let base = styles[spec.style ?? "body"] ?? styles["body"] ?? (13, "regular")
        return (max(1, min(200, spec.size ?? base.0)), spec.weight ?? base.1)
    }
}
