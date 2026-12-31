import CLoomBridge
import Foundation
import LoomBridge

extension VM {
    static let hostKey = "LoomCore.VM.environment"

    static func eval(_ bytes: [UInt8], index: Int, slots: [Value], locals: [Value], functions: [Value] = [], env: LoomEnvironment?, work: inout Int) -> Value {
        guard !bytes.isEmpty, let expression = UInt32(exactly: index), locals.count <= 255, slots.count <= 4096 else { return .null }
        let payload = LoomRustPacket(.list([.list(slots), .list(locals)] + functions)).bytes
        let thread = Thread.current.threadDictionary, previous = thread[hostKey]
        thread[hostKey] = env
        defer { thread[hostKey] = previous }
        guard let answer = try? loom_expression_evaluate(bytes, bytes.count, expression, false, payload, payload.count, LoomRustSession.ask).bytes() else { return .null }
        var reader = LoomRustReader(answer)
        guard let spent = reader.count(), let result = reader.value(), reader.isAtEnd else { return .null }
        work += spent
        return result
    }

    public static func fill(_ format: String, _ values: [String]) -> String? { LoomText.fill(format, values) }

    public static func eval(_ expr: Expr, slots: [Value], locals: [Value], env: LoomEnvironment?, program: [Expr] = []) -> Value {
        var work = 0
        return eval(expr, slots: slots, locals: locals, env: env, program: program, work: &work)
    }

    public static func eval(_ expr: Expr, slots: [Value], locals: [Value], env: LoomEnvironment?, program: [Expr] = [], work: inout Int) -> Value {
        eval(Document.expressionBytes(program + [expr]), index: program.count, slots: slots, locals: locals, env: env, work: &work)
    }

    static func library(_ name: String, _ args: [Value]) -> Value {
        guard let count = UInt8(exactly: args.count) else { return .null }
        var work = 0
        let call = Document.expressionBytes([Expr(code: args.indices.map { .local(Int32($0)) } + [.host(0, count)])])
        return eval(call, index: 0, slots: [], locals: args, functions: [.string(name)], env: nil, work: &work)
    }

    static func call(_ fn: Builtin, _ args: [Value], _ env: LoomEnvironment?) -> Value {
        guard let count = UInt8(exactly: args.count) else { return .null }
        return eval(Expr(code: args.indices.map { .local(Int32($0)) } + [.call(fn, count)]), slots: [], locals: args, env: env)
    }
}
