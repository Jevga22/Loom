public struct LoomValuePlan {
    private let expression: Int
    private let program: [UInt8]

    public init?(document: Document, input: String) {
        let facts = document.nodeFacts
        guard let plan = facts.plan, document.state.first?.name == input else { return nil }
        (expression, program) = (plan, facts.program)
    }

    public func evaluate(_ input: Value, environment: LoomEnvironment? = nil) -> Value {
        var work = 0
        return VM.eval(program, index: expression, slots: [input], locals: [], env: environment, work: &work)
    }
}
