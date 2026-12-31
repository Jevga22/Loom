import CLoomBridge
import LoomBridge; import LoomCore
import Foundation

public struct LoomMarkdown {
    public var string: String
    public var bold: [NSRange]
    public var links: [(range: NSRange, target: String)]

    public static let linksOnly = LoomRichMarkdown.linksOnly

    public static func needsParsing(_ text: String, bold: Bool = true) -> Bool {
        text.utf8.contains(UInt8(ascii: "[")) || bold && text.contains("**")
    }

    public static func parse(_ text: String, bold detectBold: Bool = true) -> LoomMarkdown {
        let count = text.utf8.count
        guard needsParsing(text, bold: detectBold), UInt32(exactly: count) != nil else {
            return LoomMarkdown(string: text, bold: [], links: [])
        }
        let options = LoomRichMarkdown.search | (detectBold ? UInt64(LOOM_MARKDOWN_BOLD) : 0)
        var result = MarkdownResult(capacity: 12 + count * 3)
        guard loom_markdown_parse(options, text, count, &result.bytes, result.bytes.count) == LOOM_BRIDGE_DONE else {
            return LoomMarkdown(string: text, bold: [], links: [])
        }
        let string = result.string()
        let bold = (0..<result.number()).map { _ in result.range() }
        let links = (0..<result.number()).map { _ in (result.range(), result.string()) }
        return LoomMarkdown(string: string, bold: bold, links: links)
    }

    public static func forEachLinkRun(_ text: String, keepUnmatchedBrackets: Bool = true, _ append: (String, String?) -> Void) {
        let count = text.utf8.count
        guard text.utf8.contains(UInt8(ascii: "[")), UInt32(exactly: count) != nil else {
            if !text.isEmpty { append(text, nil) }
            return
        }
        var result = MarkdownResult(capacity: 6 + count * 3)
        guard loom_markdown_runs(keepUnmatchedBrackets ? 1 : 0, text, count, &result.bytes, result.bytes.count) == LOOM_BRIDGE_DONE else {
            append(text, nil)
            return
        }
        while case let kind = result.byte(), kind != 0 {
            append(result.string(), kind == 2 ? result.string() : nil)
        }
    }
}

private struct MarkdownResult {
    var bytes: [UInt8]
    var position = 0

    init(capacity: Int) {
        bytes = [UInt8](repeating: 0, count: capacity)
    }

    init?(_ answer: LoomBridgeAnswer) {
        guard let data = try? answer.bytes() else { return nil }
        bytes = data
    }

    mutating func number() -> Int {
        defer { position += 4 }
        return Int(UInt32(bytes[position]) | UInt32(bytes[position + 1]) << 8 | UInt32(bytes[position + 2]) << 16 | UInt32(bytes[position + 3]) << 24)
    }

    mutating func range() -> NSRange {
        NSRange(location: number(), length: number())
    }

    mutating func string() -> String {
        let count = number()
        defer { position += count }
        return String(decoding: bytes[position..<position + count], as: UTF8.self)
    }

    mutating func byte() -> UInt8 {
        defer { position += 1 }
        return bytes[position]
    }
}

public final class LoomMarkdownTemplate {
    private let template: LoomBridgeObject?

    public init() {
        let unique = UUID().uuidString.replacingOccurrences(of: "-", with: "")
        template = try? LoomBridgeObject(loom_markdown_template(LoomRichMarkdown.search, unique, unique.utf8.count))
    }

    public func insert(_ value: String) -> String {
        guard let template, let bytes = try? loom_markdown_insert(template.id, value, value.utf8.count).bytes() else { return "" }
        return String(decoding: bytes, as: UTF8.self)
    }

    public func plainRuns(_ template: String, emphasizeLinks: Bool = false) -> Value {
        guard let object = self.template,
              var result = MarkdownResult(loom_markdown_plain_runs(object.id, template, template.utf8.count, LoomMarkdown.needsParsing(template), emphasizeLinks)) else { return .list([]) }
        var runs: [Value] = []
        while result.position < result.bytes.count {
            runs.append(.record(["text": .string(result.string()), "bold": .bool(result.byte() != 0)]))
        }
        return .list(runs)
    }

    public func substituted(_ text: String) -> String {
        guard let template, let bytes = try? loom_markdown_substitute(template.id, text, text.utf8.count).bytes() else { return text }
        return String(decoding: bytes, as: UTF8.self)
    }
}
