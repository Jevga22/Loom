import CLoomBridge
import LoomBridge
import Foundation
import LoomCore

struct CompletionTokenSnapshot {
    let tokens: [Token]
    private let restartPoints: [Lexer.RestartPoint]

    static func scan(_ source: String, previousSource: String? = nil, previous: Self? = nil) -> Self {
        if let previousSource, let previous, let updated = previous.updated(from: previousSource, to: source) { return updated }

        var lexer = Lexer(source, recordRestartPoints: true)
        do {
            let tokens = try lexer.tokens()
            return Self(tokens: tokens, restartPoints: lexer.restartPoints ?? [])
        } catch {
            return Self(tokens: LoomSyntax.lexerPartial(source), restartPoints: [])
        }
    }

    private func updated(from previousSource: String, to source: String) -> Self? {
        guard !restartPoints.isEmpty else { return nil }
        let old = Array(previousSource.utf8), new = Array(source.utf8), shorter = min(old.count, new.count)
        var prefix = 0
        while prefix < shorter, old[prefix] == new[prefix] { prefix += 1 }
        while prefix > 0, Self.continues(old, at: prefix) || Self.continues(new, at: prefix) { prefix -= 1 }
        var suffix = 0
        while suffix < shorter - prefix, old[old.count - 1 - suffix] == new[new.count - 1 - suffix] { suffix += 1 }
        while suffix > 0, Self.continues(old, at: old.count - suffix) { suffix -= 1 }
        let start = Self.length(new[..<prefix]), end = start + Self.length(old[prefix..<(old.count - suffix)])
        guard let first = restartPoints.lastIndex(where: { $0.offset <= start }), let from = Self.index(restartPoints[first].offset, in: source) else { return nil }
        let point = restartPoints[first], delta = Self.length(new[prefix..<(new.count - suffix)]) - (end - start)
        var next = restartPoints.firstIndex { $0.offset > end } ?? restartPoints.count, step = 1
        while true {
            let last = next < restartPoints.count ? restartPoints[next] : nil
            guard let to = last.map({ Self.index($0.offset + delta, in: source) }) ?? source.endIndex else { return nil }
            var lexer = Lexer(source[from..<to], offsetBase: point.offset, line: point.line, recordRestartPoints: true)
            if let changed = try? lexer.tokens(), lexer.unclosedComment == nil || last == nil {
                return replacing(first, with: changed, lexer.restartPoints, upTo: last.map { (next, $0, delta, lexer.line - $0.line) })
            }
            if last == nil { return Self(tokens: LoomSyntax.lexerPartial(source), restartPoints: []) }
            (next, step) = (min(restartPoints.count, next + step), step * 4)
        }
    }

    private func replacing(_ first: Int, with changed: [Token], _ added: [Lexer.RestartPoint]?, upTo last: (index: Int, point: Lexer.RestartPoint, delta: Int, lines: Int)?) -> Self {
        let point = restartPoints[first]
        var tokens: [Token] = []
        tokens.reserveCapacity(point.tokenIndex + changed.count + (last.map { self.tokens.count - $0.point.tokenIndex } ?? 0))
        tokens.append(contentsOf: self.tokens.prefix(point.tokenIndex))
        tokens.append(contentsOf: last == nil ? changed[...] : changed.dropLast())
        guard let added else { return Self(tokens: tokens, restartPoints: []) }
        var points = Array(restartPoints.prefix(first + 1))
        for next in added where last.map({ next.offset < $0.point.offset + $0.delta }) ?? true {
            points.append(Lexer.RestartPoint(offset: next.offset, line: next.line, tokenIndex: point.tokenIndex + next.tokenIndex))
        }
        if let last {
            let moved = tokens.count - last.point.tokenIndex
            if last.delta == 0, last.lines == 0 {
                tokens.append(contentsOf: self.tokens[last.point.tokenIndex...])
            } else {
                for token in self.tokens[last.point.tokenIndex...] { tokens.append(token.moved(by: last.delta, lines: last.lines)) }
            }
            for next in restartPoints[last.index...] {
                points.append(Lexer.RestartPoint(offset: next.offset + last.delta, line: next.line + last.lines, tokenIndex: next.tokenIndex + moved))
            }
        }
        return Self(tokens: tokens, restartPoints: points)
    }

    private static func continues(_ bytes: [UInt8], at index: Int) -> Bool { index < bytes.count && bytes[index] & 0xC0 == 0x80 }

    private static func length(_ bytes: ArraySlice<UInt8>) -> Int {
        var length = 0
        for byte in bytes { length += (byte & 0xC0 == 0x80 ? 0 : 1) + (byte >= 0xF0 ? 1 : 0) }
        return length
    }

    private static func index(_ offset: Int, in source: String) -> String.Index? {
        String.Index(source.utf16.index(source.utf16.startIndex, offsetBy: offset), within: source)
    }
}

private extension Token {
    func moved(by offset: Int, lines: Int) -> Token {
        func moved(_ location: Location) -> Location { Location(line: location.line + lines, column: location.column, offset: location.offset + offset) }
        var token = self
        token.loc = moved(loc)
        token.end += offset
        if contentLine != 0 { token.contentLine += lines }
        if !interpolations.isEmpty { token.interpolations = interpolations.map(moved) }
        return token
    }
}

extension LoomRustReader {
    mutating func optionalText() -> String? { byte() == 1 ? text() : nil }

    mutating func symbolRange() -> NSRange? {
        guard let location = count(), let length = count() else { return nil }
        return NSRange(location: location, length: length)
    }

    mutating func parameterDocs() -> [LoomParameterDoc]? {
        items(minimum: 8) { input -> LoomParameterDoc? in
            guard let name = input.text() else { return nil }
            let type = input.optionalText(), fallback = input.optionalText()
            guard let optional = input.byte() else { return nil }
            return LoomParameterDoc(name: name, type: type, defaultValue: fallback, optional: optional != 0, summary: input.optionalText())
        }
    }

    mutating func pairs() -> [(String, String)]? {
        items(minimum: 8) { input -> (String, String)? in
            guard let name = input.text(), let value = input.text() else { return nil }
            return (name, value)
        }
    }
}

func symbolQuery(_ command: String, _ values: [Value], in document: LoomBridgeObject? = nil) -> LoomRustReader {
    let bytes = LoomRustPacket(.list([.string(command)] + values)).bytes
    let output = try? withExtendedLifetime(document) { try loom_symbol_query(document?.id ?? 0, bytes, bytes.count).bytes() }
    return LoomRustReader(output ?? [])
}

struct DocumentSymbols {
    enum CursorScope: UInt8, Equatable {
        case topLevel
        case view
        case action
        case scene3D
        case textSpans
        case source
        case typeAnnotation
        case typeBody
    }

    struct StateInfo {
        let name: String, typeName: String?, sourceCall: String?
        let range: NSRange
    }

    struct FunctionInfo {
        let name: String, params: [LoomParameterDoc], returnType: String?
        let isAsync: Bool, range: NSRange
    }

    struct ComponentInfo {
        let name: String, params: [LoomParameterDoc], range: NSRange
    }

    struct HandlerInfo {
        let name: String, params: [String], range: NSRange
    }

    struct LocalInfo {
        let name: String, typeName: String?, range: NSRange
        let scopeEnd: Int

        static func read(_ input: inout LoomRustReader) -> Self? {
            guard let name = input.text() else { return nil }
            let typeName = input.optionalText()
            guard let range = input.symbolRange(), let scope = input.symbolRange() else { return nil }
            return Self(name: name, typeName: typeName, range: range, scopeEnd: NSMaxRange(scope))
        }
    }

    let document: LoomBridgeObject?
    let source: String, tokens: [Token], importedLibraries: Set<String>
    let moduleAliases: [String: String], states: [StateInfo]
    let functions: [FunctionInfo], components: [ComponentInfo], handlers: [HandlerInfo]
    let types: [String: (fields: [(String, String)], range: NSRange)]
    let enums: [String: (cases: [String], range: NSRange)], locals: [LocalInfo]

    static func scan(_ source: String, tokens cachedTokens: [Token]? = nil) -> DocumentSymbols {
        DocumentSymbols(source: source, tokens: cachedTokens)
    }

    private init(source: String, tokens cached: [Token]?) {
        self.source = source
        if let cached { tokens = cached }
        else {
            var lexer = Lexer(source)
            tokens = (try? lexer.tokens()) ?? LoomSyntax.lexerPartial(source)
        }
        let bytes = Array(source.utf8)
        document = try? LoomBridgeObject(loom_compiler_symbols(0, bytes, bytes.count))
        var data = symbolQuery("declarations", [.int(0)], in: document)
        importedLibraries = Set(data.items { $0.text() } ?? [])
        moduleAliases = Dictionary(data.pairs() ?? [], uniquingKeysWith: { _, next in next })
        states = data.items { input -> StateInfo? in
            guard let name = input.text() else { return nil }
            let type = input.optionalText(), call = input.optionalText()
            guard let range = input.symbolRange() else { return nil }
            return StateInfo(name: name, typeName: type, sourceCall: call, range: range)
        } ?? []
        functions = data.items { input -> FunctionInfo? in
            guard let name = input.text(), let params = input.parameterDocs() else { return nil }
            let result = input.optionalText()
            guard let flag = input.byte(), let range = input.symbolRange() else { return nil }
            return FunctionInfo(name: name, params: params, returnType: result, isAsync: flag != 0, range: range)
        } ?? []
        components = data.items { input -> ComponentInfo? in
            guard let name = input.text(), let params = input.parameterDocs(), let range = input.symbolRange() else { return nil }
            return ComponentInfo(name: name, params: params, range: range)
        } ?? []
        handlers = data.items { input -> HandlerInfo? in
            guard let name = input.text(), let params = input.items({ $0.text() }), let range = input.symbolRange() else { return nil }
            return HandlerInfo(name: name, params: params, range: range)
        } ?? []
        let records = data.items { input -> (String, ([(String, String)], NSRange))? in
            guard let name = input.text(), let fields = input.pairs(), let range = input.symbolRange() else { return nil }
            return (name, (fields, range))
        } ?? []
        types = Dictionary(records, uniquingKeysWith: { _, next in next })
        let cases = data.items { input -> (String, ([String], NSRange))? in
            guard let name = input.text(), let names = input.items({ $0.text() }), let range = input.symbolRange() else { return nil }
            return (name, (names, range))
        } ?? []
        enums = Dictionary(cases, uniquingKeysWith: { _, next in next })
        locals = data.items(LocalInfo.read) ?? []
    }

    private func query(_ command: String, _ offset: Int, _ arguments: Value...) -> LoomRustReader {
        symbolQuery(command, [.int(offset)] + arguments, in: document)
    }

    func scope(at offset: Int) -> CursorScope {
        var input = query("scope", offset)
        return input.byte().flatMap(CursorScope.init(rawValue:)) ?? .topLevel
    }

    func isAfterAwait(at location: Int, dotted: Bool) -> Bool { query("await", location, .bool(dotted)).firstFlag }

    func localsInScope(at offset: Int) -> [LocalInfo] {
        var input = query("locals", offset)
        return input.items(LocalInfo.read) ?? []
    }

    func localForDocumentation(named name: String, at offset: Int) -> LocalInfo? {
        var input = query("documented", offset, .string(name))
        return LocalInfo.read(&input)
    }

    func hasLocalOrState(named name: String, at offset: Int) -> Bool { query("value", offset, .string(name)).firstFlag }

    func variableType(named name: String, at offset: Int) -> String? {
        var input = query("type", offset, .string(name))
        return input.text()
    }

    func recordFields(forType raw: String) -> [(String, String)]? {
        var input = query("fields", 0, .string(raw))
        return input.pairs()
    }

    func expectedEnumName(beforeDotAt dotPos: Int) -> String? {
        var input = query("enum", dotPos)
        return input.text()
    }

    func isComparison(beforeDotAt dotPos: Int) -> Bool { query("comparison", dotPos).firstFlag }

    func stateDoc(_ s: StateInfo) -> LoomDocEntry {
        var sig = "state \(s.name)"
        if let t = s.typeName { sig += ": \(t)" }
        if let src = s.sourceCall { sig += " from \(src)(...)" }
        let summary = s.sourceCall.map { "State slot fed by \($0)." } ?? (s.typeName.map { "State slot of type \($0)." } ?? "Document state slot.")
        return LoomDocEntry(name: s.name, qualifiedName: s.name, category: "This Document", kind: .state, signature: sig, returnType: s.typeName, summary: summary, insertTemplate: s.name, sourceLocation: .document(s.range))
    }

    func localDoc(_ l: LocalInfo) -> LoomDocEntry {
        let sig = l.typeName.map { "let \(l.name): \($0)" } ?? "let \(l.name)"
        let summary = l.typeName.map { "Local value of type \($0)." } ?? "Local variable or parameter in scope."
        return LoomDocEntry(name: l.name, qualifiedName: l.name, category: "This Document", kind: .state, signature: sig, returnType: l.typeName, summary: summary, insertTemplate: l.name, sourceLocation: .document(l.range))
    }

    func functionDoc(_ f: FunctionInfo) -> LoomDocEntry {
        let pSig = f.params.map(\.displayLabel).joined(separator: ", ")
        var sig = "\(f.isAsync ? "async " : "")func \(f.name)(\(pSig))"
        if let r = f.returnType { sig += " -> \(r)" }
        let insert = "\(f.name)(\(f.params.map { "\($0.name): " }.joined(separator: ", ")))"
        return LoomDocEntry(name: f.name, qualifiedName: f.name, category: "This Document", kind: f.isAsync ? .async : .pure, signature: sig, parameters: f.params, returnType: f.returnType, summary: "Document helper function.", insertTemplate: insert, sourceLocation: .document(f.range))
    }

    func componentDoc(_ c: ComponentInfo) -> LoomDocEntry {
        let pSig = c.params.map(\.displayLabel).joined(separator: ", ")
        let sig = "\(c.name)(\(pSig))"
        let insertArgs = c.params.map { "\($0.name): " }.joined(separator: ", ")
        let insert = c.params.isEmpty ? "\(c.name)()" : "\(c.name)(\(insertArgs))"
        return LoomDocEntry(name: c.name, qualifiedName: c.name, category: "This Document", kind: .component, signature: sig, parameters: c.params, summary: "Document component.", insertTemplate: insert, sourceLocation: .document(c.range))
    }

    func handlerDoc(_ h: HandlerInfo) -> LoomDocEntry {
        let sig = "on \(h.name)(\(h.params.joined(separator: ", ")))"
        return LoomDocEntry(name: h.name, qualifiedName: h.name, category: "This Document", kind: .action, signature: sig, parameters: h.params.map { LoomParameterDoc(name: $0) }, summary: "Document event handler.", sourceLocation: .document(h.range))
    }

    func typeDoc(_ name: String) -> LoomDocEntry? {
        guard let info = types[name] else { return nil }
        let fieldsStr = info.fields.map { "\($0.0): \($0.1)" }.joined(separator: ", ")
        let sig = "type \(name) { \(fieldsStr) }"
        return LoomDocEntry(name: name, qualifiedName: name, category: "This Document", kind: .type, signature: sig, returnShape: "{ \(fieldsStr) }", summary: "Document record type with \(info.fields.count) field\(info.fields.count == 1 ? "" : "s").", insertTemplate: name, sourceLocation: .document(info.range))
    }

    func enumDoc(_ name: String) -> LoomDocEntry? {
        guard let info = enums[name] else { return nil }
        let casesStr = info.cases.joined(separator: ", ")
        let sig = "enum \(name) { \(casesStr) }"
        return LoomDocEntry(name: name, qualifiedName: name, category: "This Document", kind: .type, signature: sig, returnShape: casesStr, summary: "Document enum with cases: \(casesStr).", insertTemplate: name, sourceLocation: .document(info.range))
    }

    func allDocEntries() -> [LoomDocEntry] {
        var out: [LoomDocEntry] = []
        out += components.map(componentDoc)
        out += functions.map(functionDoc)
        out += states.map(stateDoc)
        out += types.keys.sorted().compactMap(typeDoc)
        out += enums.keys.sorted().compactMap(enumDoc)
        out += handlers.map(handlerDoc)
        return out
    }
}

extension LoomCompletion {
    static func typedMembers(_ source: String, replacing range: NSRange, data: LoomCompletionData, tokens: [Token] = []) -> [LoomCompletionItem]? {
        EditorRequest("members", source, NSMaxRange(range), data)?.completion()?.1
    }

    static func browserModuleEntries(_ source: String, data: LoomCompletionData) -> [LoomDocEntry] {
        guard let request = EditorRequest("modules", source, 0, data) else { return [] }
        var input = request.reader
        return input.items { request.entry(&$0) } ?? []
    }
}
