import Foundation
import LoomCore

public enum LoomFile {
    public static func canOpen(fileName: String) -> Bool {
        (fileName as NSString).pathExtension.lowercased() == "loom"
    }

    public static func source(_ bytes: Data, fileName: String) throws -> String {
        guard canOpen(fileName: fileName) else {
            throw LoomCompilation.Failure(message: "only .loom source files are accepted")
        }
        guard bytes.count <= LoomRuntimeLimits.sourceBytes, let source = String(data: bytes, encoding: .utf8) else {
            throw LoomCompilation.Failure(message: "expected UTF-8 Loom source of at most 1 MiB")
        }
        return source
    }

    public static func load(_ bytes: Data, fileName: String, prelude: String? = nil) throws -> Document {
        try LoomCompilation.document(source(bytes, fileName: fileName), prelude: prelude, libraries: nil, trust: .untrusted)
    }
}
