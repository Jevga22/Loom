import LoomCore

extension ColorRef {
    var isLiteral: Bool {
        switch self {
        case .rgba: return true
        case let .alpha(base, _), let .fixed(base, _): return base.isLiteral
        case let .mix(a, b, _), let .mixColors(a, b, _), let .mixHSB(a, b, _): return a.isLiteral && b.isLiteral
        case .token, .themed, .shade: return false
        }
    }
}
