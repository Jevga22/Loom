public enum LoomSecretEdit {
    public static func report(_ text: String, kind: Value = .string("type")) -> Value {
        .record(["kind": kind, "length": .int(text.utf16.count)])
    }

    public static func report(_ value: Value) -> Value {
        guard case let .record(fields) = value else { return report(value.text) }
        if let code = fields["code"] { return report(code.text, kind: fields["kind"] ?? .string("type")) }
        return report(fields["text"]?.text ?? "")
    }
}
