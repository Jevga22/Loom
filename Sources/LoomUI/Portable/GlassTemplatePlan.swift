import Foundation
import LoomGeometry

enum LoomGlassTemplatePlan {
    enum Surface: Equatable {
        case template, rounded, outline

        var masksToBounds: Bool { self == .rounded }
        var borderWidth: CGFloat { self == .rounded ? 0.5 : 0 }

        func withOutline(hasPath: Bool, hasTint: Bool) -> Surface {
            guard self != .template else { return .template }
            return hasPath && hasTint ? .outline : .rounded
        }
    }

    static func replacement<Layer>(for key: LoomGlassKey, replacing current: LoomGlassKey?,
                                   clone: (LoomGlassKey) -> [Layer]?) -> (surface: Surface, layers: [Layer])? {
        guard key != current else { return nil }
        if !key.shaped, let layers = clone(key) { return (.template, layers) }
        return (.rounded, [])
    }

    static let side: CGFloat = 64
    static let cacheLimit = 32
    static let backdropFilterName = "glassBackground"

    static var templateBounds: CGRect {
        CGRect(x: 0, y: 0, width: side, height: side)
    }

    static var templateCornerRadius: CGFloat {
        side / 2
    }

    static func adaptiveAppearanceValue(dark: Bool) -> Int {
        dark ? 2 : 1
    }

    static func shouldEvictCache(count: Int) -> Bool {
        count >= cacheLimit
    }

    static func isCustomSDFLayer(className: String) -> Bool {
        className.hasSuffix("SDFLayer") && !className.hasPrefix("CA")
    }

    static func isPortalLayer(className: String) -> Bool {
        className.hasSuffix("SDFPortalLayer")
    }

    static func matchesTemplateSize(_ frame: CGRect) -> Bool {
        frame == templateBounds
    }

    static func matchesTemplateCornerRadius(_ radius: CGFloat) -> Bool {
        radius == templateCornerRadius
    }
}
