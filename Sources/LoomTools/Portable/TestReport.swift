import Foundation
import LoomCompiler
import LoomCore

public struct LoomTestReport: Encodable {
    public struct Result: Codable {
        public let file: String
        public let name: String
        public let scenario: String?
        public let line: Int
        public let error: String?
        /// What the Rust runner says about the test beside its result.
        public var notes: [String]? = nil
        public var passed: Bool { error == nil }
    }

    public let tests: [Result]
    public var passed: Int { tests.filter(\.passed).count }
    public var failed: Int { tests.count - passed }

    private enum CodingKeys: String, CodingKey { case tests, passed, failed }

    public func encode(to encoder: Encoder) throws {
        var container = encoder.container(keyedBy: CodingKeys.self)
        try container.encode(tests, forKey: .tests)
        try container.encode(passed, forKey: .passed)
        try container.encode(failed, forKey: .failed)
    }
}

extension LoomTestReport: Decodable {
    public init(from decoder: Decoder) throws {
        tests = try decoder.container(keyedBy: CodingKeys.self).decode([Result].self, forKey: .tests)
    }
}

extension LoomTestReport {
    public var summary: String {
        let failures = tests.compactMap { test in test.error.map { "\(test.file):\(test.line) \(test.name): \($0)" } }
        return (["\(passed) passed, \(failed) failed"] + failures).joined(separator: "\n")
    }
}
