import LoomCore
import XCTest

final class MenuNavigationTests: XCTestCase {
    private let separator = LoomMenuEntry(title: "", separator: true)

    func testPurifyKeepsOnlySeparatorsBetweenGroups() {
        let copy = LoomMenuEntry(title: "Copy")
        let paste = LoomMenuEntry(title: "Paste", enabled: false)
        let entries = LoomMenuEntry.purify([separator, copy, separator, separator, paste, separator])
        XCTAssertEqual(entries.map(\.title), ["Copy", "", "Paste"])
        XCTAssertTrue(LoomMenuEntry.purify([separator, separator]).isEmpty)
    }

    func testPurifyCleansTheSeparatorsOfSubmenus() {
        let copy = LoomMenuEntry(title: "Copy")
        let inner = LoomMenuEntry(title: "Inner", submenu: [copy, separator])
        let outer = LoomMenuEntry(title: "More", submenu: [separator, inner, separator, separator, copy, separator])
        let submenu = LoomMenuEntry.purify([outer])[0].submenu
        XCTAssertEqual(submenu.map(\.title), ["Inner", "", "Copy"])
        XCTAssertEqual(submenu.first?.submenu.map(\.title), ["Copy"])
    }

    func testSubmenuTracksItsSourceAndUsesTitlesOnlyForSourcelessRows() {
        final class Source {}
        let source = Source()
        let child = LoomMenuEntry(title: "Work")
        let menu = LoomMenuEntry(title: "Folders", submenu: [child], source: source)
        XCTAssertTrue(menu.opensSubmenu(titled: "Renamed", from: source))
        XCTAssertFalse(menu.opensSubmenu(titled: "Folders", from: Source()))
        let lazy = LoomMenuEntry(title: "Folders", loadSubmenu: { _ in })
        XCTAssertTrue(lazy.opensSubmenu(titled: "Folders", from: nil))
        XCTAssertFalse(lazy.opensSubmenu(titled: "Renamed", from: nil))
        XCTAssertFalse(child.opensSubmenu(titled: "Work", from: nil))
    }

    func testArrowNavigationSkipsInertRowsAndWrapsOnlyThroughEnabledItems() {
        var heading = LoomMenuEntry(title: "Group")
        heading.inert = true
        let disabled = LoomMenuEntry(title: "Paste", enabled: false)
        let entries = [heading, LoomMenuEntry(title: "Copy"), separator, disabled, LoomMenuEntry(title: "Cut")]
        XCTAssertEqual(LoomMenuNavigation.next(entries, from: nil), 1)
        XCTAssertEqual(LoomMenuNavigation.next(entries, from: 1), 3)
        XCTAssertEqual(LoomMenuNavigation.next(entries, from: 4), 4)
        XCTAssertEqual(LoomMenuNavigation.previous(entries, from: 1), 1)
        XCTAssertEqual(LoomMenuNavigation.step(entries, from: 1, forward: true, wrap: true), 4)
        XCTAssertEqual(LoomMenuNavigation.step(entries, from: 4, forward: true, wrap: true), 1)
        XCTAssertEqual(LoomMenuNavigation.step(entries, from: 1, forward: false, wrap: true), 4)
        XCTAssertNil(LoomMenuNavigation.step([heading, disabled, separator], from: nil, forward: true, wrap: true))
    }

    func testTypeAheadIgnoresLeadingEmojiAndMatchesTheFirstEligiblePrefix() {
        let entries = [LoomMenuEntry(title: "📁 Folder", enabled: false), LoomMenuEntry(title: "📂 Folder settings")]
        let query = LoomMenuNavigation.typed(" (FoL) ")
        XCTAssertEqual(query, "FoL")
        XCTAssertEqual(LoomMenuNavigation.search(entries, query: query), 0)
        XCTAssertEqual(LoomMenuNavigation.search(entries, query: query, enabledOnly: true), 1)
        XCTAssertNil(LoomMenuNavigation.search(entries, query: "settings"))
    }

    func testTypeAheadIgnoresEveryFormOfLeadingEmojiButKeepsDigits() {
        let rows: [(title: String, keys: String)] = [
            ("1 hour", "1"),
            ("❤\u{FE0F} Favorites", "fav"),
            ("❤ Loved", "lov"),
            ("⭐\u{FE0F} Starred", "sta"),
            ("🗂 Work", "wor"),
            ("👨\u{200D}👩\u{200D}👧 Family", "fam"),
            ("👍🏽 Liked", "lik"),
            ("🇳🇱 Dutch", "dut"),
            ("🏴\u{E0067}\u{E0062}\u{E0065}\u{E006E}\u{E0067}\u{E007F} English", "eng"),
            ("1\u{FE0F}\u{20E3} Unread", "unr"),
            ("Ⓜ\u{FE0F} Metro", "met")
        ]
        let entries = rows.map { LoomMenuEntry(title: $0.title) }
        for (index, row) in rows.enumerated() {
            var query = ""
            var selected: Int?
            for key in row.keys {
                query += LoomMenuNavigation.typed(String(key))
                selected = LoomMenuNavigation.search(entries, query: query) ?? selected
            }
            XCTAssertEqual(selected, index, row.title)
        }
    }

    func testCommandKeysPreferPrintableInputAndTheLastMatchingRow() {
        XCTAssertEqual(LoomMenuNavigation.commandKey(characters: "r", fallback: "⌘S"), "⌘R")
        XCTAssertNil(LoomMenuNavigation.commandKey(characters: ".", fallback: "⌘C"))
        XCTAssertEqual(LoomMenuNavigation.commandKey(characters: "с", fallback: "⌘C"), "⌘C")
        let entries = [LoomMenuEntry(title: "Copy", key: "⌘C"), LoomMenuEntry(title: "Copy link", key: "⌘C")]
        XCTAssertEqual(LoomMenuNavigation.keyEquivalent(entries, key: "⌘C"), 1)
        let disabled = [entries[0], LoomMenuEntry(title: "Copy link", enabled: false, key: "⌘C")]
        XCTAssertEqual(LoomMenuNavigation.keyEquivalent(disabled, key: "⌘C"), 0)
        XCTAssertNil(LoomMenuNavigation.keyEquivalent([disabled[1]], key: "⌘C"))
    }

    func testReturnMatchesTheFirstEnabledLeafAndNeverRepeatsAnExplicitAction() {
        let key = LoomMenuNavigation.ReturnKey(control: true, option: true, shift: true, command: true)
        XCTAssertEqual(key.label(for: "\r"), "⌃⌥⇧⌘↩")
        XCTAssertEqual(key.label(for: "\u{3}"), "⌃⌥⇧⌘⌤")
        XCTAssertNil(key.label(for: "r"))
        let entries = [
            LoomMenuEntry(title: "Unavailable", enabled: false, key: "⌃⌥⇧⌘↩"),
            LoomMenuEntry(title: "More", key: "⌃⌥⇧⌘↩", loadSubmenu: { _ in }),
            LoomMenuEntry(title: "First", key: "⌃⌥⇧⌘⌤"),
            LoomMenuEntry(title: "Second", key: "⌃⌥⇧⌘↩")
        ]
        XCTAssertEqual(key.selection(in: entries, selected: 3, isRepeat: false), 2)
        XCTAssertNil(key.selection(in: entries, selected: 3, isRepeat: true))
        XCTAssertNil(key.selection(in: [LoomMenuEntry(title: "Other")], selected: 0, isRepeat: false))
    }

    func testPlainReturnDefersToAnExplicitActionBeforeTheSelectedSubmenu() {
        let key = LoomMenuNavigation.ReturnKey(control: false, option: false, shift: false, command: false)
        let menu = LoomMenuEntry(title: "More", submenu: [LoomMenuEntry(title: "Rename")])
        XCTAssertEqual(key.selection(in: [menu], selected: 0, isRepeat: false), 0)
        XCTAssertNil(key.selection(in: [menu], selected: 1, isRepeat: false))
        let entries = [menu, LoomMenuEntry(title: "Save", key: "↩")]
        XCTAssertEqual(key.selection(in: entries, selected: 0, isRepeat: false), 1)
        XCTAssertNil(key.selection(in: entries, selected: 0, isRepeat: true))
    }
}
