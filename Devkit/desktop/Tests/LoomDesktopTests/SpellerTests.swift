import CLoomHost
import LoomNavigation
@testable import LoomDesktop
@testable import LoomRenderer
import LoomSpelling
@testable import LoomUI
import XCTest
#if os(Windows)
import ucrt
#endif

private func setEnvironment(_ values: [String: String?]) -> () -> Void {
    let old = Dictionary(uniqueKeysWithValues: values.keys.map { ($0, ProcessInfo.processInfo.environment[$0]) })
    for (name, value) in values {
        #if os(Windows)
        _ = _putenv_s(name, value ?? "")
        #else
        if let value { setenv(name, value, 1) } else { unsetenv(name) }
        #endif
    }
    return { _ = setEnvironment(old) }
}

extension XCTestCase {
    func dictionaryChecker(affixes: String, words: String, language: String = "en_US", inBackground: Bool = false) throws -> LoomSpellingChecker {
        let folder = try temporaryFolder(), places = ["DICPATH", "XDG_DATA_HOME", "XDG_DATA_DIRS", "LOCALAPPDATA"]
        try affixes.write(to: folder.appendingPathComponent(language + ".aff"), atomically: true, encoding: .utf8)
        try words.write(to: folder.appendingPathComponent(language + ".dic"), atomically: true, encoding: .utf8)
        var values: [String: String?] = ["LANGUAGE": "en_US", "LC_ALL": "en_US"]
        for name in places { values[name] = folder.path }
        let restore = setEnvironment(values)
        defer { restore() }
        return try XCTUnwrap(LoomSpellingChecker(loom_host_speller(), inBackground: inBackground))
    }

    func settle(_ editor: LoomTypesetEditor) {
        let end = Date(timeIntervalSinceNow: 10)
        repeat {
            Thread.sleep(forTimeInterval: 0.001)
            LoomHostMotion.advance(to: LoomHostMotion.now())
        } while editor.stopAsking != nil && Date() < end
        XCTAssertTrue(editor.stopAsking == nil, "the speller is still being waited for")
    }

    func misspellings(in text: String) -> [Range<Int>] {
        let editor = LoomTypesetEditor()
        editor.isContinuousSpellCheckingEnabled = true
        editor.setAttributedText(NSAttributedString(string: text, attributes: editor.typingAttributes))
        let marks = (0..<editor.length).map { editor.spellingMark(at: $0) == .spelling }
        return marks.indices.split { !marks[$0] }.map { $0.startIndex..<$0.endIndex }
    }
}

final class SpellerTests: HostedEditorTestCase {
    func testTheSpellerOfTheHostAnswersOnTheMainThread() throws {
        let folder = try temporaryFolder()
        try "SET UTF-8\n".write(to: folder.appendingPathComponent("en_US.aff"), atomically: true, encoding: .utf8)
        try "1\nhello\n".write(to: folder.appendingPathComponent("en_US.dic"), atomically: true, encoding: .utf8)
        let restore = setEnvironment(["DICPATH": folder.path])
        defer {
            restore()
            (Screen.speller, LoomTypesetEditor.speller) = (nil, nil)
        }
        Desktop.installSpeller(inBackground: true)
        try mountEditor(frame: CGRect(x: 20, y: 60, width: 300, height: 200))
        editor.isContinuousSpellCheckingEnabled = true
        editor.setAttributedText(NSAttributedString(string: "hello loomish", attributes: editor.typingAttributes))
        XCTAssertNil(editor.spellingMark(at: 8))
        let end = Date(timeIntervalSinceNow: 20)
        while editor.stopAsking != nil && Date() < end { stageFrames(size, step: 0.02) }
        XCTAssertEqual([2, 8].map { editor.spellingMark(at: $0) }, [nil, .spelling])
        let redraws = (LoomHostMotion.onNeedsFrame, LoomHostMotion.onNeedsWindowFrame)
        defer { (LoomHostMotion.onNeedsFrame, LoomHostMotion.onNeedsWindowFrame) = redraws }
        var asked: [UInt32] = []
        (LoomHostMotion.onNeedsFrame, LoomHostMotion.onNeedsWindowFrame) = ({ asked.append(0) }, { asked.append($1) })
        editor.checkSpellingAgain()
        XCTAssertEqual(asked, [])
    }

    func testTheOptionTakesOneTextAlone() throws {
        XCTAssertEqual(try Options(["--spell", "a text"]).spell, "a text")
        XCTAssertThrowsError(try Options(["--spell"]))
        XCTAssertThrowsError(try Options(["screen.loom", "--spell", "a"]))
        XCTAssertThrowsError(try Options(["--spell", "a", "--size", "10x10"]))
    }
}
