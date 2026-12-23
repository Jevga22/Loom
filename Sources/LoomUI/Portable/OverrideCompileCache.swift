import Foundation
import LoomCore

public final class LoomOverrideCompileCache {
    private struct Entry {
        let source: Data
        let prelude: String?
        let trust: LoomTrust
        let refusesSensitive: Bool
        let result: Result<Document, Error>
    }

    private let lock = NSLock()
    private var entries: [String: Entry] = [:]
    private var locks: [String: NSLock] = [:]
    private var compileCount = 0

    public init() {}

    public var compiles: Int {
        lock.lock()
        defer { lock.unlock() }
        return compileCount
    }

    public func document(id: String, source: Data, prelude: String?, trust: LoomTrust, refusesSensitive: Bool = false, compile: () throws -> Document) throws -> Document {
        lock.lock()
        let idLock = locks[id] ?? NSLock()
        locks[id] = idLock
        lock.unlock()
        idLock.lock()
        defer { idLock.unlock() }
        lock.lock()
        let hit = entries[id]
        lock.unlock()
        if let hit, hit.trust == trust, hit.refusesSensitive == refusesSensitive, hit.prelude == prelude, hit.source == source {
            return try hit.result.get()
        }
        let result = Result { try compile() }
        lock.lock()
        compileCount += 1
        if case .failure(let failure as LoomCompilation.Failure) = result, failure.transient {
            entries[id] = nil
        } else {
            entries[id] = Entry(source: source, prelude: prelude, trust: trust, refusesSensitive: refusesSensitive, result: result)
        }
        lock.unlock()
        return try result.get()
    }
}
