import XCTest
import LoomCore
@testable import LoomCompiler

final class ComponentContractTests: XCTestCase {
    private let pill = """
    component Pill(title, tint = "accent") {
        Button { Text(title).color(tint) }.onTap { emit("pick", title) }.id("pill").accessibility(title, role: "button")
    }
    """

    private func contract(version: Int = 1, protected: Bool = false) -> LoomComponentContract {
        LoomComponentContract(name: "Pill", family: "test", version: version, summary: "A pill", parameters: ["title", "tint"],
                              events: ["pick": [1]], ids: ["pill"], roles: ["button"], protected: protected, sample: "title: \"Hi\"")
    }

    private func compose(_ layers: [LoomSkinLayer], protected: Bool = false, version: Int = 1) -> LoomSkinComposition {
        LoomSkinComposer.compose(prelude: pill, protectedPrelude: pill, contracts: ["Pill": contract(version: version, protected: protected)],
                                 definition: { $0 == "Pill" ? self.pill : nil }, layers: layers, legacy: { _, _ in "" })
    }

    private func layer(_ id: String, _ body: String, official: Bool = false, version: Int = 1) -> LoomSkinLayer {
        LoomSkinLayer(id: id, official: official, components: ["Pill": "component Pill(title, tint = \"accent\") {\n" + body + "\n}"], versions: ["Pill": version])
    }

    func testAnImplementationKeepingTheContractReplacesTheBuiltIn() throws {
        let result = compose([layer("desk", #"Button { Text(title).font(size: 14, weight: "bold") }.onTap { emit("pick", title) }.id("pill").accessibility(title, role: "button")"#)])
        XCTAssertEqual(result.failures, [:])
        XCTAssertEqual(result.implementations, ["Pill": "desk"])
        XCTAssertNil(result.protectedPrelude)
        let document = try LoomCompiler.compile("Pill(title: \"Go\")", prelude: LoomCompiler.PreparedPrelude(result.prelude), libraries: LoomLibraries(), trust: .user)
        XCTAssertNil(contract().violation(in: document))
    }

    func testScreenContractsCompareOnlyTheEventsTheHostSees() throws {
        func screen(_ body: String) throws -> LoomScreenContract {
            try LoomScreenContract(LoomCompiler.compile("on dismiss() { }\n" + body, libraries: LoomLibraries(), trust: .user))
        }
        let primary = #"Button { Text("A") }.onTap { emit("primary") }"#
        let handled = try screen(primary)
        XCTAssertTrue(try handled.accepts(screen(#"VStack { \#(primary) Button { Text("Cancel") }.onTap { emit("dismiss") } }"#)))
        XCTAssertFalse(try handled.accepts(screen(#"Button { Text("A") }.onTap { emit("primary"); emit("other") }"#)))
    }

    func testOnChangeOfAtACallStaysOnTheRootAroundAField() throws {
        let runtime = LoomTestPage(document: try LoomCompiler.compile("""
        state query = ""
        state page = 0
        state open = false
        state seen = []
        component Finder(text) { VStack { if open { TextField("Find", text: text).id("input") }; Text("Results") } }
        Finder(text: $query).id("finder").onChange(of: page) { seen.append(newValue) }
        """))
        XCTAssertEqual(runtime.root.style.id, "finder")
        runtime.set("page", .int(1))
        runtime.flush()
        runtime.set("open", .bool(true))
        runtime.flush()
        var ids: [String] = []
        runtime.root.forEachDescendant { if $0.kind == .textField { ids.append($0.style.id) } }
        XCTAssertEqual(ids, ["input"])
        runtime.set("page", .int(2))
        runtime.flush()
        XCTAssertEqual(runtime.value(of: "seen"), .list([.int(1), .int(2)]))
    }
}
