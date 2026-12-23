import Foundation

struct LoomBakedGlassKey: Hashable {
    let dark: Bool
    let fill: [CGFloat]
    let radius: CGFloat
    let scale: CGFloat
    let shadow: Bool
    let border: Bool

    static let pad: CGFloat = 8
    static let fillLimit = 64

    static func radius(_ radius: CGFloat, in size: CGSize) -> CGFloat {
        max(0, min(radius, min(size.width, size.height) / 2)).rounded()
    }

    var side: CGFloat { 2 * (Self.pad + radius) + 1 }
    var pixelSize: Int { Int((side * scale).rounded(.up)) }
    var rect: CGRect {
        let pad = Self.pad
        return CGRect(x: pad, y: pad, width: side - 2 * pad, height: side - 2 * pad)
    }

    var contentsCenter: CGRect {
        let edge = (Self.pad + radius) / side
        return CGRect(x: edge, y: edge, width: 1 / side, height: 1 / side)
    }

    static func darkFill(alpha: CGFloat) -> [CGFloat] {
        [0, 0, 0, ((0.12 + alpha * 0.6) * 255).rounded() / 255]
    }

    static func mix(_ components: [CGFloat]?, dark: Bool) -> [CGFloat] {
        let base: [CGFloat] = dark ? [0.17, 0.17, 0.18] : [1, 1, 1]
        let rgb = srgb(components)
        let a = rgb[3]
        let mixed = (0..<3).map { base[$0] * (1 - a) + rgb[$0] * a }
        return (mixed + [dark ? 0.94 : 0.97]).map { ($0 * 255).rounded() / 255 }
    }

    static func srgb(_ components: [CGFloat]?) -> [CGFloat] {
        let comps = components ?? [1, 1, 1, 1]
        switch comps.count {
        case 2: return [comps[0], comps[0], comps[0], comps[1]]
        case 4: return comps
        default: return [1, 1, 1, 1]
        }
    }
}

struct LoomBakedFillKey<Color: Hashable>: Hashable {
    let tint: Color?
    let tintAlpha: CGFloat
    let dark: Bool
    let card: Color
}
