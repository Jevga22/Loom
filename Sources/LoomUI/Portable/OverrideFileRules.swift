import Foundation

public enum LoomOverrideFileRules {
    public static let defaultCoalescing: TimeInterval = 0.15
    public static func isTemplate(_ name: String) -> Bool {
        name.hasSuffix(".default.loom") || name.hasSuffix(".default.loom.sig")
    }

    public static func screenId(ofFile name: String) -> String? {
        guard !name.hasPrefix("."), !isTemplate(name) else { return nil }
        var base = name
        if base.hasSuffix(".sig") { base.removeLast(4) }
        let record = ".loom." + LoomOverrideRecord.fileExtension
        if base.hasSuffix(record) { base.removeLast(record.count - ".loom".count) }
        for ext in [".loom", ".loomb"] where base.hasSuffix(ext) {
            return String(base.dropLast(ext.count))
        }
        return nil
    }
}
