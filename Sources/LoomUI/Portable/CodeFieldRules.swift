import Foundation
import LoomCore

enum LoomCodeFieldKey: Equatable {
    case digit(Int)
    case delete
    case move(right: Bool)
    case submit
    case leave(forward: Bool)
    case refuse
    case ignore
    case pass

    init(_ event: LoomInputEvent, locked: Bool, busy: Bool) {
        let isTab = event.keyCode == 48, shift = event.eventModifiers.contains(.shift)
        if locked {
            self = isTab ? .leave(forward: !shift) : .ignore
        } else if busy, !isTab {
            self = .ignore
        } else if !event.eventModifiers.isDisjoint(with: [.command, .control]) {
            self = .pass
        } else if let digit = LoomKeyNames.digit(event.keyCode) {
            self = .digit(digit)
        } else if isTab {
            self = .move(right: !shift)
        } else {
            switch LoomKeyNames.navigation(event.keyCode) {
            case "delete": self = .delete
            case "right": self = .move(right: true)
            case "left": self = .move(right: false)
            case "return": self = .submit
            default: self = event.characters?.isEmpty == false ? .refuse : .ignore
            }
        }
    }
}

struct LoomCodeFieldNames {
    private static let key = "VoiceOver.Common.DigitOf"

    let digit: String

    init(localized: (String) -> String?) {
        let text = localized(Self.key) ?? Self.key
        digit = text == Self.key ? "Digit %d of %d" : text
    }

    func cell(_ index: Int, of count: Int) -> String { String(format: digit, index + 1, count) }
}

extension LoomCodeEntry {
    func text(at index: Int) -> String {
        guard digits.indices.contains(index), let digit = digits[index] else { return "" }
        return "\(digit)"
    }

    func outlined(isFocused: Bool, locked: Bool) -> Int? { isFocused && !locked ? focused : nil }

    static func pasted(_ texts: [String]) -> [Int]? {
        texts.lazy.map { text in
            text.compactMap { $0.unicodeScalars.first?.properties.generalCategory == .decimalNumber ? $0.wholeNumberValue : nil }
        }.first { !$0.isEmpty }
    }
}
