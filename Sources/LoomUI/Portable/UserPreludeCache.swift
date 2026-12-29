import CLoomBridge
import Foundation
import LoomCore

extension LoomUserPrelude.Entry {
    var launchFields: [String]? {
        switch compiled {
        case .file where !key.isEmpty: return ["file", servedKey, key]
        case .served: return ["served", servedKey, key]
        case let .failure(reason) where !key.isEmpty: return ["failure", servedKey, key, reason]
        case .memory, .file, .failure: return nil
        }
    }

    init?(launchFields fields: [String]) {
        guard (3...4).contains(fields.count) else { return nil }
        switch (fields[0], fields.count) {
        case ("file", 3) where !fields[2].isEmpty:
            self.init(servedKey: fields[1], key: fields[2], compiled: .file)
        case ("served", 3):
            self.init(servedKey: fields[1], key: fields[2], compiled: .served)
        case ("failure", 4) where !fields[2].isEmpty:
            self.init(servedKey: fields[1], key: fields[2], compiled: .failure(fields[3]))
        default:
            return nil
        }
    }
}

extension LoomUserPrelude {
    struct Build {
        let abi: String
        let trust: LoomTrust
        let refusesSensitive: Bool

        func cacheKey(id: String, source: Data, prelude: String, keepsSensitive: Bool) -> String {
            let sensitive = refusesSensitive && !keepsSensitive ? "refuses sensitive" : "allows sensitive"
            let parts = ["loom-user-prelude-v\(cacheVersion)", abi, "trust \(trust.rawValue)", sensitive, id, prelude, LoomOverrideRecord.sha256(source)]
            return LoomOverrideRecord.sha256(parts.joined(separator: "\n"))
        }

        private var bundled: Bool { abi.hasPrefix("bundled ") }

        func indexName(for url: URL) -> String {
            bundled ? url.lastPathComponent + "." + launchIndexName : launchIndexName
        }

        func launchIndex(_ table: Table) -> [String: Any]? {
            let listed = table.entries.compactMapValues(\.launchFields)
            guard !listed.isEmpty else { return nil }
            return [
                "v": cacheVersion, "abi": abi, "trust": Int(trust.rawValue), "sensitive": refusesSensitive,
                "prelude": table.key, "components": bundled ? table.url.lastPathComponent : table.url.path, "entries": listed, "ineligible": table.ineligible.sorted(),
                "bytes": 0, "body": LoomOverrideRecord.sha256(Data()),
            ]
        }

        func launchTable(_ header: [String: Any], key: String, url: URL, allowsOtherBuild: Bool, valid: (String) -> Bool) -> Table? {
            guard header["v"] as? Int == cacheVersion, header["abi"] as? String == abi || allowsOtherBuild,
                  header["trust"] as? Int == Int(trust.rawValue), header["sensitive"] as? Bool == refusesSensitive,
                  header["prelude"] as? String == key, header["components"] as? String == (bundled ? url.lastPathComponent : url.path),
                  let listed = header["entries"] as? [String: [String]] else { return nil }
            var entries: [String: Entry] = [:]
            for (id, fields) in listed where valid(id) { entries[id] = Entry(launchFields: fields) }
            let ineligible = Set((header["ineligible"] as? [String] ?? []).filter(valid))
            return Table(key: key, url: url, entries: entries, ineligible: ineligible)
        }
    }

    static func cacheRecord(_ compiled: Compiled, id: String, key: String, modules: [String: String]) -> (header: [String: Any], body: Data)? {
        var header: [String: Any] = ["v": cacheVersion, "id": id, "key": key, "modules": modules]
        switch compiled {
        case let .memory(data):
            header["body"] = LoomOverrideRecord.sha256(data)
            header["bytes"] = data.count
            return (header, data)
        case let .failure(reason):
            header["failure"] = reason
            return (header, Data())
        case .served:
            header["unchanged"] = true
            return (header, Data())
        case .file:
            return nil
        }
    }

    static func compiled(in header: [String: Any], id: String, key: String, moduleHash: (String) -> String?) -> Compiled? {
        guard describes(header, id: id, key: key) else { return nil }
        let modules = header["modules"] as? [String: String] ?? [:]
        for (path, hash) in modules {
            guard moduleHash(path) == hash else { return nil }
        }
        if let failure = header["failure"] as? String { return .failure(failure) }
        return header["unchanged"] as? Bool == true ? .served : .file
    }

    static func cacheFile(_ header: [String: Any], body: Data = Data()) -> (json: Data, payload: Data)? {
        guard let json = try? JSONSerialization.data(withJSONObject: header, options: [.sortedKeys]) else { return nil }
        let size = loom_prelude_payload(json.count, body.count)
        guard size != 0 else { return nil }
        var payload = Data(capacity: size)
        payload.append(lengthPrefix(json.count))
        payload.append(json)
        payload.append(body)
        return (json, payload)
    }

    static func remember(_ skin: String, files: Set<String>, in recent: inout [(String, Set<String>)]) {
        recent.removeAll { $0.0 == skin }
        recent.insert((skin, files), at: 0)
        recent = Array(recent.prefix(3))
    }

    static func keptFiles(active: Set<String>, older: [Set<String>], budget: Int = 32 << 20, size: (String) -> Int?) -> Set<String> {
        var keep = active
        var budget = budget
        for keys in older {
            for key in keys where !keep.contains(key) {
                guard let size = size(key), size > 0, size <= budget else { continue }
                keep.insert(key)
                budget -= size
            }
        }
        return keep
    }

    static func cacheKey(fileName name: String) -> String? {
        let suffix = loom_prelude_suffix(name, name.utf8.count, cacheExtension, cacheExtension.utf8.count)
        guard suffix > 0, name.suffix(suffix).utf8.count == suffix else { return nil }
        return String(name.dropLast(suffix))
    }
}
