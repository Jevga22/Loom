import Foundation

public struct LoomSourceSite: Hashable, Codable, CustomStringConvertible {
    public var file: String?
    public var line: Int
    public var column: Int

    public init(file: String?, line: Int, column: Int) {
        self.file = file
        self.line = line
        self.column = column
    }

    public var description: String { "\(file ?? "document"):\(line):\(column)" }
}

public struct LoomSymbol: Hashable, Codable {
    public enum Kind: String, Codable {
        case function, lambda, component, expression
    }

    public var name: String
    public var kind: Kind
    public var site: LoomSourceSite?
    public var parent: Int32

    public init(name: String, kind: Kind, site: LoomSourceSite?, parent: Int32 = -1) {
        self.name = name
        self.kind = kind
        self.site = site
        self.parent = parent
    }
}

public enum LoomDocumentFunction: Hashable {
    case pure(index: Int32, arity: Int)
    case action(async: Bool)
    case higherOrder
}

public final class LoomDebugSymbols: Hashable {
    public var exprs: [Int32: LoomSymbol] = [:]
    public var documentFunctions: [String: LoomDocumentFunction] = [:]
    public var calls: [LoomSymbol] = []
    public var nodeCalls: [Int32: Int32] = [:]
    public var nodeSites: [Int32: LoomSourceSite] = [:]

    public init() {}

    public static func == (a: LoomDebugSymbols, b: LoomDebugSymbols) -> Bool { true }
    public func hash(into h: inout Hasher) {}

    public func assignRootFile(_ name: String, directories: [String] = []) {
        let prefixes = directories.map { $0.hasSuffix("/") ? $0 : $0 + "/" }
        func fill(_ site: LoomSourceSite?) -> LoomSourceSite? {
            guard var site else { return nil }
            if let file = site.file {
                guard let prefix = prefixes.first(where: { file.hasPrefix($0) }) else { return site }
                site.file = String(file.dropFirst(prefix.count))
            } else {
                site.file = name
            }
            return site
        }
        for (key, symbol) in exprs { exprs[key]?.site = fill(symbol.site) }
        for i in calls.indices { calls[i].site = fill(calls[i].site) }
        for (key, site) in nodeSites { nodeSites[key] = fill(site) }
    }

    public func componentChain(ofNode node: Int32) -> [LoomSymbol] {
        var chain: [LoomSymbol] = []
        var call = nodeCalls[node] ?? -1
        while call >= 0 && Int(call) < calls.count && chain.count < 64 {
            chain.append(calls[Int(call)])
            call = calls[Int(call)].parent
        }
        return chain
    }
}

struct LoomDebugSymbolSlot: Hashable {
    var symbols: LoomDebugSymbols?
    var pageID: String?

    static func == (a: LoomDebugSymbolSlot, b: LoomDebugSymbolSlot) -> Bool { true }
    func hash(into h: inout Hasher) {}
}
