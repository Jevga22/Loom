import Foundation
import LoomCore

public struct LoomTimeValue: Equatable {
    public var hours: Int
    public var minutes: Int
    public var seconds: Int?

    public init(hours: Int, minutes: Int, seconds: Int? = nil) {
        self.hours = hours
        self.minutes = minutes
        self.seconds = seconds
    }

    init(_ value: Value) {
        guard case let .record(r) = value else {
            self.init(hours: 0, minutes: 0)
            return
        }
        let seconds = r["seconds"] ?? .null
        self.init(hours: r["hours"]?.asInt ?? 0, minutes: r["minutes"]?.asInt ?? 0, seconds: seconds == .null ? nil : seconds.asInt)
    }

    static func limit(_ field: Int) -> Int { field == 0 ? 23 : 59 }

    var value: Value {
        .record(["hours": .int(hours), "minutes": .int(minutes), "seconds": seconds.map { .int($0) } ?? .null])
    }

    var fields: [Int] { [hours, minutes] + (seconds.map { [$0] } ?? []) }

    var digits: [String] { fields.map { $0 < 10 ? "0\($0)" : "\($0)" } }

    func field(at index: Int) -> Int? { fields.indices.contains(index) ? fields[index] : nil }

    func setting(_ field: Int, _ v: Int) -> LoomTimeValue {
        var t = self
        switch field {
        case 0: t.hours = v
        case 1: t.minutes = v
        default: t.seconds = v
        }
        return t
    }
}

struct LoomTimePickerState {
    enum Key: Equatable {
        case digit(Int)
        case move(right: Bool)
        case leave
        case ignored
    }

    struct Entry: Equatable {
        let time: LoomTimeValue
        let advances: Bool
    }

    private static let tab: UInt16 = 48, escape: UInt16 = 53
    private static let digits: [UInt16: Int] = [29: 0, 18: 1, 19: 2, 20: 3, 21: 4, 23: 5, 22: 6, 26: 7, 28: 8, 25: 9, 82: 0, 83: 1, 84: 2, 85: 3, 86: 4, 87: 5, 88: 6, 89: 7, 91: 8, 92: 9]

    private(set) var time = LoomTimeValue(hours: 0, minutes: 0)
    private(set) var focusedField: Int?
    private var replaces = false

    static func key(_ code: UInt16, shift: Bool, busy: Bool) -> Key {
        if busy, code != tab, code != escape { return .ignored }
        if let digit = digits[code] { return .digit(digit) }
        switch code {
        case tab: return .move(right: !shift)
        case 124: return .move(right: true)
        case 123: return .move(right: false)
        case escape: return .leave
        default: return .ignored
        }
    }

    mutating func show(_ next: LoomTimeValue) -> Bool {
        guard next != time else { return false }
        if let field = focusedField, next.field(at: field) != time.field(at: field) { replaces = true }
        apply(next)
        return true
    }

    mutating func apply(_ next: LoomTimeValue) {
        time = next
        focusedField = focusedField.map { min($0, next.fields.count - 1) }
    }

    mutating func aim(at field: Int?) { focusedField = field }

    mutating func select(_ field: Int) -> Bool {
        guard field != focusedField else { return false }
        begin(at: field)
        return true
    }

    mutating func begin(at field: Int? = nil) {
        focusedField = field ?? focusedField ?? 0
        replaces = true
    }

    mutating func end() {
        focusedField = nil
        replaces = false
    }

    func neighbor(right: Bool) -> Int {
        let count = time.fields.count, current = focusedField ?? 0
        return right ? (current + 1 < count ? current + 1 : 0) : (current > 0 ? current - 1 : count - 1)
    }

    mutating func type(_ digit: Int) -> Entry? {
        guard let field = focusedField, let current = time.field(at: field) else { return nil }
        guard !replaces, current > 0, current < 10 else {
            replaces = false
            return Entry(time: time.setting(field, digit), advances: false)
        }
        return Entry(time: time.setting(field, min(current * 10 + digit, LoomTimeValue.limit(field))), advances: true)
    }

    mutating func adjust(_ field: Int, up: Bool) -> LoomTimeValue? {
        guard let value = time.field(at: field) else { return nil }
        if field == focusedField { replaces = true }
        let limit = LoomTimeValue.limit(field)
        return time.setting(field, up ? (value >= limit ? 0 : value + 1) : (value <= 0 ? limit : value - 1))
    }
}

struct LoomTimePickerLayout: Equatable {
    let fields: [CGRect]
    let separators: [CGRect]

    init?(size: CGSize, fields sizes: [CGSize], separator: CGSize) {
        guard sizes.count >= 2 else { return nil }
        func frame(_ s: CGSize, x: CGFloat) -> CGRect { CGRect(x: x, y: ((size.height - s.height) / 2).rounded(), width: s.width, height: s.height) }
        let hours = sizes[0], minutes = sizes[1]
        let x = sizes.count < 3 ? size.width - minutes.width - 30 : ((size.width - minutes.width) / 2).rounded()
        let seconds = sizes.dropFirst(2).map { frame($0, x: x + minutes.width + separator.width + 5) }
        fields = [frame(hours, x: x - hours.width - separator.width - 5), frame(minutes, x: x)] + seconds
        separators = [frame(separator, x: x - separator.width - 2), frame(separator, x: x + minutes.width + 3)]
    }

    func field(at point: CGPoint) -> Int? { fields.firstIndex { $0.contains(point) } }
}
