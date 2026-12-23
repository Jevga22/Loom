import Foundation

enum LoomThemeIdentity {
    typealias FontSizes = [String: (CGFloat, String)]

    static func hash<Color, Font: Hashable, Family: Hashable>(colors: [String: Color], fontSizes: FontSizes, nativeFonts: [String: Font], isDark: Bool, filter: LoomColorFilter?,
                                                              family: Family?, components: (Color) -> (count: Int, values: [CGFloat])) -> Int {
        var hasher = Hasher()
        hasher.combine(unordered(colors) { color, hasher in
            let (count, values) = components(color)
            hasher.combine(count)
            for value in values { hasher.combine(value) }
        })
        hasher.combine(unordered(fontSizes) { font, hasher in
            hasher.combine(font.0)
            hasher.combine(font.1)
        })
        hasher.combine(nativeFonts)
        hasher.combine(isDark)
        hasher.combine(filter)
        hasher.combine(family)
        return hasher.finalize()
    }

    static func sameSizes(_ a: FontSizes, _ b: FontSizes) -> Bool {
        a.count == b.count && a.allSatisfy { key, value in b[key].map { $0 == value } ?? false }
    }

    private static func unordered<Value>(_ values: [String: Value], _ combine: (Value, inout Hasher) -> Void) -> Int {
        values.reduce(0) { sum, entry in
            var hasher = Hasher()
            hasher.combine(entry.key)
            combine(entry.value, &hasher)
            return sum &+ hasher.finalize()
        }
    }
}

protocol LoomThemePalette {
    associatedtype Color: Equatable
    associatedtype Icons: AnyObject
    associatedtype Segments: Equatable
    var identity: Int { get }
    var colors: [String: Color] { get }
    var isDark: Bool { get }
    var colorFilter: LoomColorFilter? { get }
    var symbolsOnly: Bool { get }
    var imageScale: CGFloat? { get }
    var icons: Icons? { get }
    var compactSegmentStyle: Segments? { get }
    func sameFonts(_ other: Self) -> Bool
}

extension LoomThemePalette {
    func looksLike(_ other: Self) -> Bool {
        identity == other.identity && colorFilter == other.colorFilter && symbolsOnly == other.symbolsOnly && isDark == other.isDark && imageScale == other.imageScale && icons === other.icons
            && compactSegmentStyle == other.compactSegmentStyle && colors == other.colors && sameFonts(other)
    }
}
