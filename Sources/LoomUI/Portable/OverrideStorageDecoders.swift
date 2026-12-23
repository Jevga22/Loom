import Foundation
import LoomCore

private func overrideDate(_ value: Any?) -> Date? {
    (value as? NSNumber).map { Date(timeIntervalSince1970: $0.doubleValue) }
}

extension LoomOverrideRecord {
    init(data: Data, isValidScreenID: (String) -> Bool) throws {
        guard data.count <= LoomOverrideRecord.maxBytes,
              let object = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any],
              object["format"] as? String == LoomOverrideRecord.format,
              let id = object["id"] as? String, isValidScreenID(id),
              let baseSource = object["baseSource"] as? String, let source = object["source"] as? String,
              let request = object["request"] as? String,
              let created = overrideDate(object["created"]), let updated = overrideDate(object["updated"]),
              let state = (object["state"] as? String).flatMap(State.init(rawValue:)) else {
            throw LoomOverrideError("not a Loom change record")
        }
        let diff: String
        if let text = object["diff"] as? String {
            diff = text
        } else if let encoded = object["diffBase64"] as? String, let bytes = Data(base64Encoded: encoded), let text = String(data: bytes, encoding: .utf8) {
            diff = text
        } else {
            throw LoomOverrideError("not a Loom change diff")
        }
        let base = object["base"].flatMap { LoomOverrideBase(json: $0) }
        self.init(id: id, base: base, baseSource: baseSource, source: source, request: request, diff: diff, created: created, updated: updated,
                  state: state, reason: object["reason"] as? String ?? "", redoRequested: overrideDate(object["redoRequested"]),
                  attempts: (object["attempts"] as? NSNumber)?.intValue ?? 0)
    }
}

extension LoomOverrideHistory {
    static func fileName(id: String) -> String {
        "\(id).loom.\(LoomOverrideHistory.fileExtension)"
    }

    static func isValidID(_ id: String, isValidScreenID: (String) -> Bool) -> Bool {
        id == componentsID || isValidScreenID(id)
    }

    init(data: Data, isValidScreenID: (String) -> Bool) throws {
        guard data.count <= LoomOverrideHistory.maxBytes,
              let object = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any],
              object["format"] as? String == LoomOverrideHistory.format,
              let id = object["id"] as? String, Self.isValidID(id, isValidScreenID: isValidScreenID),
              let current = (object["current"] as? NSNumber)?.intValue,
              let created = overrideDate(object["created"]),
              let list = object["versions"] as? [[String: Any]], list.count <= LoomOverrideHistory.maxVersions else {
            throw LoomOverrideError("not a Loom change history")
        }
        var versions: [Version] = []
        for entry in list {
            guard let number = (entry["version"] as? NSNumber)?.intValue, number > (versions.last?.version ?? 0),
                  let request = entry["request"] as? String, let date = overrideDate(entry["date"]),
                  let summary = entry["summary"] as? String, let source = entry["source"] as? String,
                  source.utf8.count <= LoomRuntimeLimits.sourceBytes else {
                throw LoomOverrideError("not a Loom change history")
            }
            versions.append(Version(version: number, request: request, date: date, summary: summary, source: source,
                                    base: entry["base"].flatMap { LoomOverrideBase(json: $0) },
                                    baseSource: entry["baseSource"] as? String ?? "", diff: entry["diff"] as? String ?? ""))
        }
        self.init(id: id, current: current, created: created, versions: versions)
        guard numbers.contains(current) else { throw LoomOverrideError("not a Loom change history") }
    }
}
