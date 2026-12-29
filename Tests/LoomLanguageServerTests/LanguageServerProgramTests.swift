import Foundation
@testable import LoomLanguageServer
import LoomWireBytes
import XCTest

final class LanguageServerProgramTests: XCTestCase {
    private final class Program {
        private let process = Process(), input = Pipe(), output = Pipe()
        private let condition = NSCondition()
        private var received: [[String: Any]] = []
        private var isFinished = false
        private var id = 0

        init(_ arguments: [String] = [], folder: URL? = nil) throws {
            let places = [Bundle.main.bundleURL, Bundle(for: LanguageServerProgramTests.self).bundleURL, URL(fileURLWithPath: CommandLine.arguments[0])]
            let candidates = places.flatMap { [$0, $0.deletingLastPathComponent()] }.flatMap { [$0.appendingPathComponent("loomc"), $0.appendingPathComponent("loomc.exe")] }
            guard let executable = candidates.first(where: { FileManager.default.isExecutableFile(atPath: $0.path) }) else { throw XCTSkip("loomc isn't built beside the tests") }
            process.executableURL = executable
            process.arguments = ["lsp"] + arguments
            if let folder { process.currentDirectoryURL = folder }
            (process.standardInput, process.standardOutput) = (input, output)
            try process.run()
            Thread.detachNewThread { [self] in
                var frames = LoomServerFrames()
                while true {
                    let data = output.fileHandleForReading.availableData
                    condition.lock()
                    received += frames.append(data).map(LoomLanguageServer.message)
                    isFinished = data.isEmpty
                    condition.broadcast()
                    condition.unlock()
                    if data.isEmpty { return }
                }
            }
        }

        deinit { if process.isRunning { process.terminate() } }

        func write(_ data: Data) { input.fileHandleForWriting.write(data) }

        func tell(_ method: String, _ params: [String: Any] = [:]) { write(LoomServerFrames.frame(["jsonrpc": "2.0", "method": method, "params": params])) }

        func wait(_ seconds: Double = 60, _ matches: ([String: Any]) -> Bool) -> [String: Any]? {
            let end = Date(timeIntervalSinceNow: seconds)
            condition.lock()
            defer { condition.unlock() }
            while true {
                if let index = received.firstIndex(where: matches) { return received.remove(at: index) }
                guard !isFinished, condition.wait(until: end) else { return nil }
            }
        }

        func ask(_ method: String, _ params: [String: Any] = [:]) throws -> [String: Any] {
            id += 1
            let id = id
            write(LoomServerFrames.frame(["jsonrpc": "2.0", "id": id, "method": method, "params": params]))
            return try XCTUnwrap(wait { $0["id"] as? Int == id }, "no answer to \(method)")
        }

        func open(_ uri: String, _ text: String) { tell("textDocument/didOpen", ["textDocument": ["uri": uri, "languageId": "loom", "version": 1, "text": text] as [String: Any]]) }

        func issues(_ uri: String, version: Int) throws -> [[String: Any]] {
            let message = wait {
                guard $0["method"] as? String == "textDocument/publishDiagnostics", let params = $0["params"] as? [String: Any] else { return false }
                return params["uri"] as? String == uri && params["version"] as? Int == version
            }
            return try XCTUnwrap((message?["params"] as? [String: Any])?["diagnostics"] as? [[String: Any]], "no errors for version \(version) of \(uri)")
        }

        func at(_ uri: String, _ line: Int, _ character: Int) -> [String: Any] {
            ["textDocument": ["uri": uri], "position": ["line": line, "character": character], "context": ["includeDeclaration": true]]
        }

        func stop() throws -> Int32 {
            XCTAssertNotNil(try ask("shutdown")["result"])
            tell("exit")
            process.waitUntilExit()
            return process.terminationStatus
        }
    }

    private func folder(_ files: [String: String]) throws -> URL {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent("loomc-lsp-\(UUID().uuidString)")
        addTeardownBlock { try? FileManager.default.removeItem(at: root) }
        for (name, text) in files {
            let file = root.appendingPathComponent(name)
            try FileManager.default.createDirectory(at: file.deletingLastPathComponent(), withIntermediateDirectories: true)
            try Data(text.utf8).write(to: file)
        }
        return root.standardizedFileURL.resolvingSymlinksInPath()
    }

    func testServerMatchesRecordedSwiftAnswers() throws {
        let library = #"{"name": "notes", "summary": "Notes.", "functions": [{"name": "notes.add", "parameters": ["text"], "parameterDetails": [{"name": "text", "type": "string", "nullable": false}], "optional": 0, "kind": "action", "access": "app", "summary": "Adds a note."}]}"#
        let root = try folder(["prelude.loom": "component Badge(text, tint = .red) { Text(text) }", "notes.json": library, "Loom/parts.loom": "component Tile(text: string) { Text(text) }\nlet caption = \"🙂\""])
        let texts = [
            "import notes\r\nimport text\r\nstate name: string = \"é🙂\"\r\nText(name).padding(8).onTap { notes.add(name) }\r\nText(str(text.measure(name)))\r\nBadge(text: name)\r\n",
            "import parts from \"./parts.loom\"\ntype Song { title: string }\nenum Tab { all, unread }\nstate song: Song = [\"title\": \"a\"]\nstate tab: Tab = .all\nparts.Tile(text: song.title)\nif tab == .unread { Text(parts.caption) }",
            "Physics { Rect().body(.dynamic, friction: 1) }\nText(\"a\").onTap { let clock = after(1) { }\n clock.can", "Text(\"a"
        ]
        func answers() throws -> [NSDictionary] {
            let program = try Program(["--prelude", "prelude.loom", "--library", "notes.json"], folder: root)
            var out = [try program.ask("initialize") as NSDictionary]
            for (number, text) in texts.enumerated() {
                let uri = root.appendingPathComponent("Loom/\(number).loom").absoluteString
                program.open(uri, text)
                out.append(["issues": try program.issues(uri, version: 1)])
                for (line, row) in text.components(separatedBy: .newlines).enumerated() {
                    for character in 0...row.utf16.count {
                        for method in ["completion", "hover", "signatureHelp", "definition"] {
                            out.append(try program.ask("textDocument/" + method, program.at(uri, line, character)) as NSDictionary)
                        }
                    }
                }
                program.tell("textDocument/didClose", ["textDocument": ["uri": uri]])
            }
            XCTAssertEqual(try program.stop(), 0)
            return out
        }
        let file = URL(fileURLWithPath: #filePath).deletingLastPathComponent().deletingLastPathComponent().appendingPathComponent("Fixtures/language-server.json.zst")
        let bytes = try XCTUnwrap(LoomZstandard.frames(Array(Data(contentsOf: file))[...], expected: 13981358))
        let recording = String(decoding: bytes, as: UTF8.self).replacingOccurrences(of: "$ROOT", with: root.absoluteString.trimmingCharacters(in: CharacterSet(charactersIn: "/")))
        let swift = try XCTUnwrap(JSONSerialization.jsonObject(with: Data(recording.utf8)) as? [NSDictionary])
        let rust = try answers()
        XCTAssertEqual(rust.count, swift.count)
        for (a, b) in zip(rust, swift) { XCTAssertEqual(a, b) }
    }
}
