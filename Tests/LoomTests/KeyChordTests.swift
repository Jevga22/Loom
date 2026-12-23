import XCTest
@testable import LoomCore

final class KeyChordTests: XCTestCase {
    func testNamedKeysCarryTheirCodeAndCharacter() throws {
        let known: [(String, UInt16, String)] = [
            ("return", 36, "\r"), ("enter", 76, "\r"), ("Escape", 53, "\u{1b}"), ("pageUp", 116, "\u{f72c}"),
            ("delete", 51, "\u{7f}"), ("forwardDelete", 117, "\u{f728}"), ("space", 49, " "), ("tab", 48, "\t")
        ]
        for (name, code, characters) in known {
            let chord = try XCTUnwrap(LoomKeyChord(name), name)
            XCTAssertEqual(chord.keyCode, code, name)
            XCTAssertEqual(chord.characters, characters, name)
            XCTAssertEqual(chord.modifiers, [], name)
        }
    }

    func testNavigationNamesAgreeWithTheirKeyCodes() throws {
        for name in ["left", "right", "up", "down", "escape", "pageUp", "pageDown", "home", "end", "return", "delete", "forwardDelete", "space"] {
            XCTAssertEqual(LoomKeyNames.navigation(try XCTUnwrap(LoomKeyChord(name)).keyCode), name)
        }
    }

    func testCharactersSitOnTheirPhysicalKeys() throws {
        let codes: [(String, UInt16)] = [("a", 0), ("v", 9), ("b", 11), ("6", 22), ("5", 23), ("0", 29), ("l", 37), ("k", 40), ("m", 46), ("Z", 6)]
        for (key, code) in codes {
            let chord = try XCTUnwrap(LoomKeyChord(key), key)
            XCTAssertEqual(chord.keyCode, code, key)
            XCTAssertEqual(chord.characters, key.lowercased())
        }
    }

    func testModifiersCombineInAnyOrder() throws {
        let chord = try XCTUnwrap(LoomKeyChord("Ctrl+shift+cmd+option+LEFT"))
        XCTAssertEqual(chord.modifiers, [.control, .shift, .command, .option])
        XCTAssertEqual(chord.key, "left")
        XCTAssertEqual(LoomKeyChord("shift+cmd+a"), LoomKeyChord("cmd+shift+A"))
    }

    func testUnknownKeysAndModifiersAreRefused() {
        for name in ["", "+", "_", "cmd+", "cmd+_", "alt+a", "left+a", "backspace", "ctrl-c", "ab", "é", "shift+f1"] {
            XCTAssertNil(LoomKeyChord(name), name)
        }
    }
}
