import Foundation
import LoomCore

extension LoomDocCatalog {
    static func physicsLabels(for call: String) -> Set<String> {
        var input = symbolQuery("labels", [.string(call)])
        return Set(input.items { $0.text() } ?? [])
    }
}
