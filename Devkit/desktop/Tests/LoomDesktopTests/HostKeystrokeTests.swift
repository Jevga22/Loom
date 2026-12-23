@testable import LoomDesktop
import LoomCompiler
import LoomCore
import XCTest

final class HostKeystrokeTests: XCTestCase {
    private func text(_ keys: String...) throws -> String? {
        let screen = try Screen(document: LoomCompiler.compile("state text = \"\"\nTextField(text: $text).frame(width: 200, height: 30)"), title: "",
                                size: CGSize(width: 200, height: 30), state: [:])
        let file = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString + ".png")
        defer { try? FileManager.default.removeItem(at: file) }
        let steps = ["--click", "20,15", "--type", "abcd"] + keys.flatMap { ["--key", $0] }
        XCTAssertTrue(try Desktop.run(screen, Options(["key.loom"] + steps + ["--shot", file.path])))
        return screen.runtime.value(of: "text")?.asString
    }

    func testDocumentedNamesBecomeHostKeystrokes() {
        let names = [("return", "enter"), ("enter", "enter"), ("delete", "backspace"), ("forwardDelete", "delete"), ("pageUp", "pageup"),
                     ("shift+cmd+left", "shift-cmd-left"), ("option+ctrl+a", "ctrl-alt-a"), ("ctrl+delete", "ctrl-backspace")]
        for (name, host) in names { XCTAssertEqual(HostKeystroke.name(name), host) }
        for name in ["backspace", "ctrl-c", "shift-left", "insert", "f5"] { XCTAssertEqual(HostKeystroke.name(name), name) }
    }

    func testKeysOfDocumentTestsEditAField() throws {
        XCTAssertEqual(try text("delete"), "abc")
        XCTAssertEqual(try text("home", "forwardDelete"), "bcd")
        XCTAssertEqual(try text("shift+left", "shift+left", "delete"), "ab")
        XCTAssertEqual(try text("backspace", "shift-left", "backspace"), "ab")
    }
}
