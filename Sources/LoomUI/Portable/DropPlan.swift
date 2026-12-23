import Foundation
import LoomCore
import LoomGeometry

enum LoomDropPlan {
    static func makeContents(
        fileURLPaths: [String],
        legacyFilenames: [String],
        hasImageType: Bool,
        hasStringType: Bool,
        stringValue: String?,
        boardName: String
    ) -> LoomDropContents {
        let files = fileURLPaths.isEmpty ? legacyFilenames : fileURLPaths
        var kinds: UInt8 = 0
        if !files.isEmpty { kinds |= DropKinds.files }
        if hasImageType { kinds |= DropKinds.image }
        let text = hasStringType ? (stringValue ?? "") : ""
        if hasStringType { kinds |= DropKinds.text }
        return LoomDropContents(kinds: kinds, files: files, text: text, board: boardName)
    }

    static func acceptsKind(_ kinds: UInt8, _ flag: UInt8) -> Bool {
        kinds & flag != 0
    }

    static func clampedShieldArea(union: CGRect, bounds: CGRect) -> CGRect? {
        let area = union.intersection(bounds)
        guard !area.isNull, !area.isEmpty else { return nil }
        return area
    }

    static func shouldShowCopyOperation(hasTargets: Bool) -> Bool {
        hasTargets
    }
}
