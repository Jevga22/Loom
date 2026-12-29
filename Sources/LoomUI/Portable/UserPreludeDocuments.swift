import CLoomBridge
import Foundation
import LoomCore

extension LoomUserPrelude {
    struct Verdict {
        weak var bundled: AnyObject?
        let trust: LoomTrust
        let states: Int
        let refusesSensitive: Bool
        let checksSkin: Bool
        let problem: String?

        func matches(_ bundled: Document, trust: LoomTrust, refusesSensitive: Bool, checksSkin: Bool) -> Bool {
            self.bundled === bundled.identityToken && states == bundled.state.count && self.trust == trust &&
                self.refusesSensitive == refusesSensitive && self.checksSkin == checksSkin
        }
    }

    final class Resolved {
        let key: String
        let document: Document
        let cost: Int
        var verdict: Verdict?

        init(key: String, document: Document, cost: Int) {
            self.key = key
            self.document = document
            self.cost = cost
        }
    }

    struct RetainedDocuments {
        private struct SettledScan {
            weak var document: AnyObject?
            let epoch: Int
        }

        static let prewarmedChildren = 4

        var maxCount = 16
        var maxCost = 3 << 20
        var epoch = 0
        private var documents: [(id: String, memo: Resolved)] = []
        private var prewarming: Set<String> = []
        private var settledScans: [String: SettledScan] = [:]

        var count: Int { documents.count }
        var cost: Int { documents.reduce(0) { $0 + $1.memo.cost } }

        subscript(id: String) -> Resolved? { documents.last { $0.id == id }?.memo }

        mutating func find(_ id: String, key: String, use: Use) -> Resolved? {
            guard let index = documents.lastIndex(where: { $0.id == id }), documents[index].memo.key == key else { return nil }
            let entry = documents[index]
            if !use.isPrewarm, index != count - 1 {
                documents.remove(at: index)
                documents.append(entry)
            }
            return entry.memo
        }

        mutating func keep(_ memo: Resolved, id: String, use: Use) -> Resolved {
            let old = documents.lastIndex { $0.id == id }
            if let old, documents[old].memo.key == memo.key { return documents[old].memo }
            let plan = loom_prelude_retain(documents.map { Int64($0.memo.cost) }, count, old ?? -1,
                                           Int64(memo.cost), maxCount, Int64(maxCost), use != .prewarm(evicting: false))
            if plan.replace, let old { documents.remove(at: old) }
            documents.removeFirst(plan.evictions)
            epoch &+= plan.evictions + (plan.replace ? 1 : 0)
            if plan.retain { documents.append((id, memo)) }
            return memo
        }

        mutating func drop(_ id: String) {
            guard let index = documents.lastIndex(where: { $0.id == id }) else { return }
            documents.remove(at: index)
            epoch &+= 1
        }

        mutating func dropAll() {
            documents = []
            settledScans = [:]
            epoch &+= 1
        }

        func isSettled(_ id: String, document token: AnyObject) -> Bool {
            guard let scan = settledScans[id] else { return false }
            return scan.epoch == epoch && scan.document === token
        }

        mutating func startPrewarming(_ children: [String], of id: String, document token: AnyObject, entries: [String: Entry]) -> [String] {
            var picked: [String] = []
            for child in children where child != id && !prewarming.contains(child) && picked.count < Self.prewarmedChildren {
                guard let entry = entries[child], entry.compiled.hasDocument, self[child]?.key != entry.key else { continue }
                picked.append(child)
            }
            guard !picked.isEmpty, count + picked.count <= maxCount else {
                settledScans[id] = SettledScan(document: token, epoch: epoch)
                return []
            }
            prewarming.formUnion(picked)
            return picked
        }

        mutating func finishPrewarming(_ id: String) { prewarming.remove(id) }
    }
}
