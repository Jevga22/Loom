import Foundation
@testable import LoomTools
import XCTest

final class LiveChangePortableTests: XCTestCase {
    private let theme = "/root/theme.json"
    private let prelude = "/root/Resources/prelude.loom"
    private let libraries = "/root/libraries.json"

    private var rules: LoomLiveRules {
        LoomLiveRules(themePath: theme, preludePath: prelude, librariesPath: libraries, preludeFamiliesDirectory: "/root/Resources/families/")
    }

    private let bare = LoomLiveRules(themePath: nil, preludePath: nil, librariesPath: nil, preludeFamiliesDirectory: nil)

    private func change(_ paths: Set<String>, rescan: Bool = false) -> LoomLiveChange {
        LoomLiveChange(paths, rescan: rescan, rules: rules)
    }

    private func flags(_ change: LoomLiveChange) -> [Bool] {
        [change.reloadsPrelude, change.reloadsLibraries, change.reloadsAppearance, change.reloadsMocks]
    }

    private func path(_ text: String) -> String {
        URL(fileURLWithPath: text).path
    }

    func testSuffixMatchesOnlyTheEndOfThePath() {
        XCTAssertTrue(LoomLiveRules.hasSuffix("/a/screen.loom", ".loom"))
        XCTAssertTrue(LoomLiveRules.hasSuffix(".loom", ".loom"))
        XCTAssertFalse(LoomLiveRules.hasSuffix("loom", ".loom"))
        XCTAssertFalse(LoomLiveRules.hasSuffix("", ".loom"))
        XCTAssertFalse(LoomLiveRules.hasSuffix("/a/screen.loom.orig", ".loom"))
        XCTAssertFalse(LoomLiveRules.hasSuffix("/a/screen.LOOM", ".loom"))
    }

    func testScreenSourcesAndMocksAreTold() {
        for source in ["/a/screen.loom", "/a b/экран one.loom", "/a/test.loom", "/a/mock.loom", "/a/screen.test.loom/real.loom"] {
            XCTAssertTrue(LoomLiveRules.isScreenSource(source), source)
            XCTAssertFalse(LoomLiveRules.isMock(source), source)
        }
        for other in ["", "/a/screen.loomb", "/a/screen.test.loom", "/a/screen.Loom"] {
            XCTAssertFalse(LoomLiveRules.isScreenSource(other), other)
            XCTAssertFalse(LoomLiveRules.isMock(other), other)
        }
        for mock in ["/a/screen.mock.loom", "/a/screen.mock.json"] {
            XCTAssertFalse(LoomLiveRules.isScreenSource(mock), mock)
            XCTAssertTrue(LoomLiveRules.isMock(mock), mock)
        }
        XCTAssertTrue(LoomLiveRules.isStrings("/a/ru.lproj/Localizable.strings"))
        XCTAssertFalse(LoomLiveRules.isStrings("/a/OldLocalizable.strings"))
        XCTAssertFalse(LoomLiveRules.isStrings("Localizable.strings"))
    }

    func testBuildDirectoryIsAWholeComponentAtAnyDepth() {
        for inside in ["/.build/a.loom", "/a/.build/debug/x/.build/a.loom", "a/.build/", "/пакет ы/.build/экран.loom"] {
            XCTAssertTrue(LoomLiveRules.containsBuildDirectory(inside), inside)
        }
        for outside in ["", "/.build", ".build/a.loom", "/a.build/a.loom", "/a/.builds/a.loom", "/a/.Build/a.loom"] {
            XCTAssertFalse(LoomLiveRules.containsBuildDirectory(outside), outside)
        }
    }

    func testWatchedPaths() {
        for watched in ["/root/a.loom", "/root/a.mock.json", "/root/a.mock.loom", "/root/ru.lproj/Localizable.strings", theme, prelude, libraries,
                        "/root/Resources/families/chat.loom"] {
            XCTAssertTrue(rules.isWatched(watched), watched)
        }
        for ignored in ["", "/root/a.swift", "/root/a.test.loom", "/root/other.json", "/root/Theme.json", "/root/.build/a.loom",
                        "/root/.build/a.mock.json", "/root/.build/ru.lproj/Localizable.strings", "/root/.build/theme.json"] {
            XCTAssertFalse(rules.isWatched(ignored), ignored)
        }
        for unset in ["", theme, libraries] {
            XCTAssertFalse(bare.isWatched(unset), unset)
        }
    }

    func testConfiguredFilesAreWatchedInsideABuildDirectory() {
        let built = LoomLiveRules(themePath: "/r/.build/theme", preludePath: "/r/.build/prelude", librariesPath: "/r/.build/libraries", preludeFamiliesDirectory: nil)
        XCTAssertTrue(built.isWatched("/r/.build/theme"))
        XCTAssertTrue(built.isWatched("/r/.build/prelude"))
        XCTAssertTrue(built.isWatched("/r/.build/libraries"))
    }

    func testPreludeFamiliesAreLoomFilesUnderTheirDirectory() {
        XCTAssertTrue(rules.isPreludeFamily("/root/Resources/families/chat.loom"))
        XCTAssertTrue(rules.isPreludeFamily("/root/Resources/families/nested/chat.loom"))
        XCTAssertFalse(rules.isPreludeFamily("/root/Resources/families/chat.json"))
        XCTAssertFalse(rules.isPreludeFamily("/root/Resources/families.loom"))
        XCTAssertFalse(rules.isPreludeFamily("/root/Resources/familiesOld/chat.loom"))
        XCTAssertFalse(bare.isPreludeFamily("/root/Resources/families/chat.loom"))
    }

    func testEachKindOfChangeReloadsItsOwnPart() {
        XCTAssertEqual(flags(change([])), [false, false, false, false])
        XCTAssertEqual(flags(change(["/root/a.loom"])), [false, false, false, false])
        XCTAssertEqual(flags(change([prelude])), [true, false, false, false])
        XCTAssertEqual(flags(change(["/root/Resources/families/chat.loom"])), [true, false, false, false])
        XCTAssertEqual(flags(change([libraries])), [false, true, false, false])
        XCTAssertEqual(flags(change([theme])), [false, false, true, false])
        XCTAssertEqual(flags(change(["/root/ru.lproj/Localizable.strings"])), [false, false, true, false])
        XCTAssertEqual(flags(change(["/root/a.mock.json"])), [false, false, false, true])
        XCTAssertEqual(flags(change([], rescan: true)), [true, true, true, true])
        XCTAssertEqual(flags(LoomLiveChange([theme, prelude, libraries], rescan: false, rules: bare)), [false, false, false, false])
    }

    func testSourcesLeaveOutMocksTestsAndFamilies() {
        let paths: Set<String> = ["/root/a.loom", "/root/a.mock.loom", "/root/a.test.loom", "/root/Resources/families/chat.loom", theme]
        XCTAssertEqual(change(paths).sources, ["/root/a.loom"])
        XCTAssertEqual(change(paths, rescan: true).sources, ["/root/a.loom"])
    }

    func testAnUnknownSourceOrARescanNeedsIndexing() {
        XCTAssertFalse(change(["/root/a.loom"]).needsIndex(["/root/a.loom", "/root/b.loom"]))
        XCTAssertTrue(change(["/root/a.loom", "/root/new.loom"]).needsIndex(["/root/a.loom"]))
        XCTAssertTrue(change(["/root/A.loom"]).needsIndex(["/root/a.loom"]))
        XCTAssertFalse(change([theme]).needsIndex([]))
        XCTAssertTrue(change([], rescan: true).needsIndex([]))
    }

    func testSourceIDsNameOnlyTheFilesTheirScreensComeFrom() {
        let one = path("/root/one/экран one.loom")
        let copy = path("/root/two/экран one.loom")
        let other = path("/root/one/other.loom")
        let unknown = path("/root/one/unknown.loom")
        let locations = ["экран one": URL(fileURLWithPath: one), "other": URL(fileURLWithPath: path("/root/elsewhere/other.loom"))]
        XCTAssertEqual(change([one, other, unknown]).sourceIDs { locations[$0] }, ["экран one"])
        XCTAssertEqual(change([copy]).sourceIDs { locations[$0] }, [])
        XCTAssertEqual(change([one, copy]).sourceIDs { locations[$0] }, ["экран one", "экран one"])
    }

    func testImportsAreTouchedFromTheScreenDirectoryDown() {
        let screen = URL(fileURLWithPath: "/root/one/screen.loom")
        XCTAssertTrue(change([path("/root/one/parts.loom")]).touchesImports(of: screen))
        XCTAssertTrue(change([path("/root/one/deep/er/parts.loom")]).touchesImports(of: screen))
        XCTAssertFalse(change([path("/root/parts.loom")]).touchesImports(of: screen))
        XCTAssertFalse(change([path("/root/oneMore/parts.loom")]).touchesImports(of: screen))
        XCTAssertFalse(change([path("/root/one/parts.mock.loom")]).touchesImports(of: screen))
    }

    func testRecompilesSourcesAndDependentsOrEverythingKnown() {
        func ids(_ change: LoomLiveChange, librariesChanged: Bool = false) -> [Set<String>] {
            let next = change.recompiles(known: ["a", "b", "c"], sourceIDs: ["a", "d", "a"], dependents: ["b"], librariesChanged: librariesChanged)
            return [next.ids, next.retryingFailures]
        }
        XCTAssertEqual(ids(change(["/root/a.loom"])), [["a", "b", "d"], ["b"]])
        XCTAssertEqual(ids(change([libraries])), [["a", "b", "d"], ["b"]])
        XCTAssertEqual(ids(change([libraries]), librariesChanged: true), [["a", "b", "c", "d"], ["b"]])
        XCTAssertEqual(ids(change([prelude])), [["a", "b", "c", "d"], ["b"]])
        XCTAssertEqual(ids(change(["/root/a.loom"], rescan: true)), [["a", "b", "c", "d"], ["a", "b", "c"]])
    }
}
