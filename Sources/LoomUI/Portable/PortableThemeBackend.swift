#if LOOM_PORTABLE
import Foundation
import LoomCore

extension LoomTheme {
    public static func systemColors(dark: Bool) -> [String: LoomColor] {
        let colors = LoomThemeDefaults.colors(dark: dark)
        return LoomThemeDefaults.systemNames.compactMapValues { colors[$0].map(rgba) }
    }

    static func brightness(_ c: LoomColor, _ amount: CGFloat) -> LoomColor? {
        c.srgbComponents.map { LoomColor.loomSRGB(ColorRef.scaledBrightness($0, Double(amount))) }
    }

    static func mixed(_ from: LoomColor, _ to: LoomColor, _ fraction: CGFloat) -> LoomColor? {
        guard let a = from.srgbComponents, let b = to.srgbComponents else { return nil }
        return .loomSRGB(ColorRef.blendedComponents(a, b, Double(fraction)))
    }

    static func mixedHSB(_ from: SIMD4<Double>, _ to: SIMD4<Double>, _ fraction: Double) -> LoomColor? {
        .loomSRGB(ColorRef.blendedHSBComponents(from, to, fraction))
    }
}
#endif
