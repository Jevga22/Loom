import Foundation

public struct LoomCodeCells: Equatable {
    public static let side: CGFloat = 40
    public static let gap: CGFloat = 8
    public static let inset: CGFloat = 10

    public let count: Int
    public let origin: CGPoint

    public init(count: Int, in size: CGSize) {
        let n = CGFloat(count)
        let width = n * Self.side + max(0, n - 1) * Self.gap + Self.inset * 2
        self.count = count
        origin = CGPoint(x: ((size.width - width) / 2).rounded() + Self.inset, y: ((size.height - Self.side) / 2).rounded())
    }

    public func frame(_ index: Int) -> CGRect {
        CGRect(x: origin.x + CGFloat(index) * (Self.side + Self.gap), y: origin.y, width: Self.side, height: Self.side)
    }

    public func index(at point: CGPoint) -> Int? { (0..<count).first { frame($0).contains(point) } }
}

public struct LoomCodeEntry: Equatable {
    public private(set) var digits: [Int?] = []
    public var focused: Int?

    public init() {}

    public var code: String { digits.compactMap { $0 }.map(String.init).joined() }
    public var isComplete: Bool { !digits.isEmpty && digits.allSatisfy { $0 != nil } }
    public var firstEmpty: Int? { digits.firstIndex { $0 == nil } }
    public var restingFocus: Int { firstEmpty ?? max(0, digits.count - 1) }
    public var caret: Int { digits.prefix(focused ?? restingFocus).reduce(0) { $1 == nil ? $0 : $0 + 1 } }

    public static func digits(in text: String) -> [Int] {
        text.compactMap { $0.unicodeScalars.first?.properties.generalCategory == .decimalNumber ? $0.wholeNumberValue : nil }
    }

    public static func sanitized(_ text: String, limit: Int) -> String {
        digits(in: text).prefix(max(0, limit)).map(String.init).joined()
    }

    public func cell(at offset: Int) -> Int {
        if let focused, offset == caret { return focused }
        let filled = digits.indices.filter { digits[$0] != nil }
        return filled.indices.contains(offset) ? filled[offset] : restingFocus
    }

    public mutating func resize(to count: Int) {
        let n = max(0, count)
        digits = Array(digits.prefix(n)) + Array(repeating: nil, count: max(0, n - digits.count))
        if let index = focused, index >= n { focused = n > 0 ? n - 1 : nil }
    }

    public mutating func set(_ digit: Int?, at index: Int) -> Bool {
        guard digits.indices.contains(index), digits[index] != digit else { return false }
        digits[index] = digit
        return true
    }

    @discardableResult
    public mutating func show(_ code: String) -> [Int] {
        let incoming = Array(Self.digits(in: code).prefix(digits.count))
        guard incoming != digits.compactMap({ $0 }) else { return [] }
        var changed: [Int] = []
        for i in digits.indices where set(i < incoming.count ? incoming[i] : nil, at: i) {
            changed.append(i)
        }
        if focused != nil { focused = restingFocus }
        return changed
    }

    public func advance(from index: Int) -> (focus: Int?, submits: Bool) {
        (index < digits.count - 1 ? index + 1 : firstEmpty, isComplete && index == digits.count - 1)
    }

    public func move(right: Bool) -> (focus: Int, submits: Bool)? {
        guard !digits.isEmpty else { return nil }
        let last = digits.count - 1, current = focused ?? 0
        return right ? (current < last ? current + 1 : 0, isComplete && current == last) : (current > 0 ? current - 1 : last, false)
    }
}
