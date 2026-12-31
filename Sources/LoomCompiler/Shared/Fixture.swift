import LoomCore

public struct LoomFixtureError: Error, CustomStringConvertible {
    public let message: String

    public init(_ message: String) {
        self.message = message
    }

    public var description: String { message }
}

public struct LoomFixtureExpression {
    let input: [String: Any]
    public let source: String
}
