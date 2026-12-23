import XCTest
import LoomCore
@testable import LoomUI

final class UserPreludeCacheTests: XCTestCase {
    private typealias Entry = LoomUserPrelude.Entry
    private typealias Table = LoomUserPrelude.Table
    private typealias Build = LoomUserPrelude.Build

    private let skin = URL(fileURLWithPath: "/skins/ocean.loomskin")
    private let build = Build(abi: "abi-1", trust: .app, refusesSensitive: false)
    private let screens = [
        "settings.main": Entry(servedKey: "s1", key: "k1", compiled: .file),
        "settings.rows": Entry(servedKey: "s2", key: "", compiled: .served),
        "chat.list": Entry(servedKey: "", key: "k3", compiled: .failure("unknown name")),
    ]

    private func table(_ entries: [String: Entry], ineligible: Set<String> = []) -> Table {
        Table(key: "prelude", url: skin, entries: entries, ineligible: ineligible)
    }

    private func stored(_ header: [String: Any]) throws -> [String: Any] {
        let file = try XCTUnwrap(LoomUserPrelude.cacheFile(header))
        XCTAssertEqual(file.payload, LoomUserPrelude.lengthPrefix(file.json.count) + file.json)
        return try XCTUnwrap(JSONSerialization.jsonObject(with: file.json) as? [String: Any])
    }

    private func restored(_ header: [String: Any], by build: Build? = nil, key: String = "prelude", url: URL? = nil, allowsOtherBuild: Bool = false) -> Table? {
        (build ?? self.build).launchTable(header, key: key, url: url ?? skin, allowsOtherBuild: allowsOtherBuild) { !$0.contains("/") }
    }

    func testALaunchIndexComesBackAsTheSameTable() throws {
        let written = try XCTUnwrap(build.launchIndex(table(screens, ineligible: ["auth.code", "auth.phone"])))
        XCTAssertEqual(written["ineligible"] as? [String], ["auth.code", "auth.phone"])
        let header = try stored(written)
        XCTAssertTrue(LoomUserPrelude.hasBody(header))
        XCTAssertEqual(header["bytes"] as? Int, 0)
        let back = try XCTUnwrap(restored(header))
        XCTAssertEqual(back.key, "prelude")
        XCTAssertEqual(back.url, skin)
        XCTAssertEqual(back.entries, screens)
        XCTAssertEqual(back.ineligible, ["auth.code", "auth.phone"])
    }

    func testOnlyCopiesOnDiskAreListed() {
        let unlisted = [
            "a": Entry(servedKey: "", key: "k", compiled: .memory(Data([1]))),
            "b": Entry(servedKey: "", key: "", compiled: .file),
            "c": Entry(servedKey: "", key: "", compiled: .failure("no source")),
        ]
        XCTAssertNil(build.launchIndex(table(unlisted, ineligible: ["auth.code"])))
        let header = build.launchIndex(table(unlisted.merging(screens) { $1 }))
        XCTAssertEqual((header?["entries"] as? [String: [String]])?.keys.sorted(), screens.keys.sorted())
    }

    func testAnIndexOfAnotherBuildSkinOrTrustIsNotTaken() throws {
        let header = try stored(XCTUnwrap(build.launchIndex(table(screens))))
        let rebuilt = Build(abi: "abi-2", trust: .app, refusesSensitive: false)
        XCTAssertNil(restored(header, by: rebuilt))
        XCTAssertEqual(restored(header, by: rebuilt, allowsOtherBuild: true)?.entries, screens)
        XCTAssertNil(restored(header, by: Build(abi: "abi-1", trust: .user, refusesSensitive: false), allowsOtherBuild: true))
        XCTAssertNil(restored(header, by: Build(abi: "abi-1", trust: .app, refusesSensitive: true), allowsOtherBuild: true))
        XCTAssertNil(restored(header, key: "changed prelude"))
        XCTAssertNil(restored(header, url: URL(fileURLWithPath: "/skins/night.loomskin")))
        for field in ["v", "abi", "trust", "sensitive", "prelude", "components", "entries"] {
            var broken = header
            broken[field] = nil
            XCTAssertNil(restored(broken), field)
        }
        var older = header
        older["v"] = LoomUserPrelude.cacheVersion - 1
        XCTAssertNil(restored(older, allowsOtherBuild: true))
    }

    func testBrokenEntriesAndScreenIDsAreLeftOut() throws {
        var header = try XCTUnwrap(build.launchIndex(table(screens)))
        header["entries"] = [
            "kept.file": ["file", "", "k"], "kept.served": ["served", "s", ""], "kept.failure": ["failure", "", "k", "reason"],
            "../escape": ["file", "", "k"], "keyless.file": ["file", "", ""], "keyless.failure": ["failure", "", "", "reason"],
            "long.file": ["file", "", "k", "x"], "short.failure": ["failure", "", "k"], "other": ["memory", "", "k"], "short": ["file", ""], "empty": [],
        ]
        header["ineligible"] = ["auth.code", "../auth"]
        let back = try XCTUnwrap(restored(stored(header)))
        XCTAssertEqual(back.entries, [
            "kept.file": Entry(servedKey: "", key: "k", compiled: .file),
            "kept.served": Entry(servedKey: "s", key: "", compiled: .served),
            "kept.failure": Entry(servedKey: "", key: "k", compiled: .failure("reason")),
        ])
        XCTAssertEqual(back.ineligible, ["auth.code"])
    }

    func testACacheKeyNamesEverythingACopyDependsOn() {
        func key(_ build: Build, id: String = "a", source: String = "Text(1)", prelude: String = "p", keepsSensitive: Bool = false) -> String {
            build.cacheKey(id: id, source: Data(source.utf8), prelude: prelude, keepsSensitive: keepsSensitive)
        }
        let user = Build(abi: "abi-1", trust: .user, refusesSensitive: true)
        let parts = ["loom-user-prelude-v\(LoomUserPrelude.cacheVersion)", "abi-1", "trust 1", "refuses sensitive", "a", "p", LoomOverrideRecord.sha256("Text(1)")]
        XCTAssertEqual(key(user), LoomOverrideRecord.sha256(parts.joined(separator: "\n")))
        XCTAssertEqual(key(build), key(build, keepsSensitive: true))
        let keys = [
            key(user), key(user, keepsSensitive: true), key(user, id: "b"), key(user, source: "Text(2)"), key(user, prelude: "q"),
            key(Build(abi: "abi-2", trust: .user, refusesSensitive: true)), key(Build(abi: "abi-1", trust: .app, refusesSensitive: true)),
        ]
        XCTAssertEqual(Set(keys).count, keys.count)
    }

    func testACopyIsReadBackWithTheModulesItWasCompiledWith() throws {
        let body = Data("compiled".utf8)
        let modules = ["/m/a.loom": "h1", "/m/b.loom": "h2"]
        let hashes = { (path: String) in modules[path] }
        let copy = try XCTUnwrap(LoomUserPrelude.cacheRecord(.memory(body), id: "a", key: "k", modules: modules))
        XCTAssertEqual(copy.body, body)
        XCTAssertEqual(copy.header["bytes"] as? Int, body.count)
        XCTAssertEqual(copy.header["body"] as? String, LoomOverrideRecord.sha256(body))
        let file = try XCTUnwrap(LoomUserPrelude.cacheFile(copy.header, body: copy.body))
        XCTAssertEqual(LoomUserPrelude.headerLength(file.payload.prefix(4), fileSize: file.payload.count), file.json.count)
        XCTAssertEqual(file.payload.suffix(body.count), body)
        let header = try XCTUnwrap(JSONSerialization.jsonObject(with: file.json) as? [String: Any])
        XCTAssertEqual(LoomUserPrelude.compiled(in: header, id: "a", key: "k", moduleHash: hashes), .file)
        XCTAssertNil(LoomUserPrelude.compiled(in: header, id: "b", key: "k", moduleHash: hashes))
        XCTAssertNil(LoomUserPrelude.compiled(in: header, id: "a", key: "l", moduleHash: hashes))
        XCTAssertNil(LoomUserPrelude.compiled(in: header, id: "a", key: "k") { $0 == "/m/a.loom" ? "h1" : "changed" })
        XCTAssertNil(LoomUserPrelude.compiled(in: header, id: "a", key: "k") { _ in nil })
    }

    func testFailuresAndServedScreensAreHeadersWithoutABody() throws {
        for compiled in [LoomUserPrelude.Compiled.failure("unknown name"), .served] {
            let copy = try XCTUnwrap(LoomUserPrelude.cacheRecord(compiled, id: "a", key: "k", modules: [:]))
            XCTAssertTrue(copy.body.isEmpty)
            XCTAssertFalse(LoomUserPrelude.hasBody(copy.header))
            XCTAssertEqual(try LoomUserPrelude.compiled(in: stored(copy.header), id: "a", key: "k") { _ in nil }, compiled)
        }
        XCTAssertNil(LoomUserPrelude.cacheRecord(.file, id: "a", key: "k", modules: [:]))
    }

    func testFilesOverTheLimitsAreNotWritten() {
        XCTAssertNil(LoomUserPrelude.cacheFile(["failure": String(repeating: "x", count: LoomUserPrelude.maxHeaderBytes)]))
        XCTAssertNil(LoomUserPrelude.cacheFile([:], body: Data(count: LoomUserPrelude.maxCacheBytes)))
        XCTAssertNotNil(LoomUserPrelude.cacheFile([:], body: Data(count: LoomUserPrelude.maxCacheBytes - 6)))
    }

    func testTheLastThreeSkinsAreRemembered() {
        var recent: [(String, Set<String>)] = []
        for (skin, file) in [("a", "1"), ("b", "2"), ("a", "3"), ("c", "4"), ("d", "5")] {
            LoomUserPrelude.remember(skin, files: [file], in: &recent)
        }
        XCTAssertEqual(recent.map(\.0), ["d", "c", "a"])
        XCTAssertEqual(recent.map(\.1), [["5"], ["4"], ["3"]])
    }

    func testOlderCopiesFillTheBudgetAndActiveOnesAlwaysStay() {
        let sizes = ["old": 60, "older": 50, "small": 40, "empty": 0, "active": 1000]
        var asked: [String] = []
        let kept = LoomUserPrelude.keptFiles(active: ["active"], older: [["old", "active"], ["older"], ["old"], ["empty"], ["gone"], ["small"]], budget: 100) {
            asked.append($0)
            return sizes[$0]
        }
        XCTAssertEqual(kept, ["active", "old", "small"])
        XCTAssertEqual(asked, ["old", "older", "empty", "gone", "small"])
        XCTAssertEqual(LoomUserPrelude.keptFiles(active: ["a"], older: [["b"]]) { _ in 32 << 20 }, ["a", "b"])
        XCTAssertEqual(LoomUserPrelude.keptFiles(active: ["a"], older: [["b"]]) { _ in (32 << 20) + 1 }, ["a"])
    }

    func testOnlyCompiledCopiesAndTheirSignaturesHaveAKey() {
        XCTAssertEqual(LoomUserPrelude.cacheKey(fileName: "0af.loomc"), "0af")
        XCTAssertEqual(LoomUserPrelude.cacheKey(fileName: "0af.loomc.sig"), "0af")
        for name in ["launch.index", "launch.index.sig", "0af.sig", "0af.loomc.tmp", "loomc", ".DS_Store"] {
            XCTAssertNil(LoomUserPrelude.cacheKey(fileName: name), name)
        }
    }
}
