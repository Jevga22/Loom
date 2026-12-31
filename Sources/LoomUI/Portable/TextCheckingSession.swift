import CLoomBridge
import Foundation

public enum LoomTextCheckingSession {
    public enum Mark: Int, Equatable { case spelling = 1, grammar = 2 }

    public enum CheckResult: Equatable {
        case spelling(NSRange)
        case grammar(range: NSRange, details: [NSRange])
    }

    public struct SubstitutionKinds: OptionSet, Equatable {
        public let rawValue: Int
        public init(rawValue: Int) { self.rawValue = rawValue }
        public static let quote = SubstitutionKinds(rawValue: 1 << 0)
        public static let dash = SubstitutionKinds(rawValue: 1 << 1)
        public static let correction = SubstitutionKinds(rawValue: 1 << 2)
        public static let replacement = SubstitutionKinds(rawValue: 1 << 3)
    }

    public struct SubstitutionSettings: Equatable {
        public let quote, dash, correction, replacement: Bool
    }

    public enum SubstitutionKind: Int, Equatable { case quote, dash, correction, replacement }

    public struct SubstitutionCandidate: Equatable {
        public let kind: SubstitutionKind
        public let range: NSRange
        public let replacement: String
    }
}

extension NSRange {
    var checking: LoomCheckingRange { LoomCheckingRange(location: location, length: length) }
    init(_ range: LoomCheckingRange) { self.init(location: range.location, length: range.length) }
}
