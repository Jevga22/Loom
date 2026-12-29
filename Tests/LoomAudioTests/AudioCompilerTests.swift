import XCTest
import LoomCompiler
import LoomCore

final class AudioCompilerTests: XCTestCase {
    func testLibraryIsDeclaredForAllTrustsAndTypeChecked() throws {
        let names = LoomStandardLibrary.audio.functions.map(\.name)
        for n in ["audio.play", "audio.playAt", "audio.playOn", "audio.start", "audio.stop", "audio.set", "audio.music", "audio.stopMusic", "audio.volume", "audio.pause", "audio.resume", "audio.stopAll", "audio.preload", "audio.duration", "audio.playing", "audio.voices"] {
            XCTAssertTrue(names.contains(n), n)
        }
        XCTAssertTrue(LoomStandardLibrary.audio.functions.allSatisfy { $0.access == .public && $0.permission == "audio" })
        XCTAssertNoThrow(try LoomCompiler.compile("import audio\non key(code) { audio.play(\"builtin:coin\", 0.5) }\nText(\"x\")", trust: .untrusted))
        XCTAssertThrowsError(try LoomCompiler.compile("import audio\non key(code) { audio.play() }\nText(\"x\")"))
        XCTAssertThrowsError(try LoomCompiler.compile("import audio\non key(code) { audio.nothing() }\nText(\"x\")"))
    }

    func testEditorSignaturesAndCompletion() {
        let modifiers = LoomDocCatalog.modifierEntries.map(\.name)
        XCTAssertTrue(modifiers.contains("sound"))
        XCTAssertTrue(modifiers.contains("audio"))
        let sound = LoomDocCatalog.modifierEntries.first { $0.name == "sound" }
        XCTAssertTrue(sound?.signature.contains("trigger?") ?? false)
        XCTAssertTrue(LoomSyntax.modifiers.contains("sound"))
        let source = "import audio\non key(code) { audio.pl"
        let items = LoomCompletion.complete(source, cursor: source.utf16.count, data: LoomCompletionData()).items.map(\.label)
        XCTAssertTrue(items.contains { $0.hasPrefix("play") }, "\(items)")
        let modSource = "Text(\"x\").sou"
        let modItems = LoomCompletion.complete(modSource, cursor: modSource.utf16.count, data: LoomCompletionData()).items.map(\.label)
        XCTAssertTrue(modItems.contains { $0.hasPrefix("sound") }, "\(modItems)")
    }
}
