import Foundation
import LoomCore

enum LoomChildDocumentPolicy {
    static func trust(_ requested: LoomTrust, parent: LoomTrust) -> LoomTrust {
        min(requested, parent)
    }

    static func initialState(_ defaults: [String: Value], state: Value) -> [String: Value] {
        var initial = defaults
        if case let .record(fields) = state {
            for (name, value) in fields { initial[name] = value }
        }
        return initial
    }

    static func writeChanges(from previous: Value, to next: Value, set: (String, Value) -> Void) -> Bool {
        guard case let .record(fields) = next else { return false }
        let old: LoomRecord?
        if case let .record(record) = previous { old = record } else { old = nil }
        var changed = false
        for (name, value) in fields where old?[name] != value {
            set(name, value)
            changed = true
        }
        return changed
    }

    static func shouldApplyTheme(previous: Int?, next: Int) -> Bool {
        previous != nil && previous != next
    }

    static func mediaRegistration(hasDocuments: Bool, hasFactory: Bool) -> Bool? {
        if hasDocuments { return true }
        return hasFactory ? nil : false
    }

    static func measurementWidth(_ maxWidth: CGFloat) -> CGFloat {
        maxWidth.isFinite ? maxWidth : 10_000
    }
}
