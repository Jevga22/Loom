import Foundation

struct LoomBakedFillKey<Color: Hashable>: Hashable {
    let tint: Color?
    let tintAlpha: CGFloat
    let dark: Bool
    let card: Color
}
