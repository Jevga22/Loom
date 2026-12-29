import XCTest
@testable import LoomCompiler
@testable import LoomCore

enum FarmShape {
    static let functions = """
    state farm = [:]
    state now = 0

    func plotsOf(f) = filter(f.plots, p => p.visible != false)
    func cropTint(f, p) = p.crop == "wheat" ? (f.weather == "rain" ? "#AAAA00" : "#FFFF00") : (p.crop == "corn" ? (f.season == "winter" ? "#886600" : "#FFAA00") : (p.stage > 2 ? "#00AA00" : "#006600"))
    func sceneLight(f) = f.weather == "rain" ? 0.6 : (f.season == "winter" ? 0.8 : (f.season == "autumn" ? 0.9 : 1.0))
    func crowsOf(f) = filter(f.crows ?? [], c => c.alive != false)
    func ownerLabel(f) = f.me != nil && f.owner == f.me.id ? "home of " + f.me.name : "visiting " + (f.owner ?? "?")
    func hudCoins(f) = "$" + str(f.me?.coins ?? 0) + " · " + str(count(f.me?.inventory?.seeds ?? []))
    func hudLevel(f) = "L" + str(f.me?.level ?? 1) + " " + str(floor((f.me?.xp ?? 0) * 100 / max(1, f.catalog?.levelXp ?? 100))) + "%"
    func catalogItems(f) = map(f.catalog?.items ?? [], it => [it.id, it.name, it.price, it.stock])
    func windowTitle(f) = f.view == "shop" ? "Shop (" + str(count(f.catalog?.items ?? [])) + ")" : f.view
    func rowMark(f, k) = k == f.sel ? ">" : " "

    """

    static func components(alias: Bool) -> String {
        let scene = alias ? "let g = f" : ""
        let sceneRef = alias ? "g" : "f"
        return """
        component FarmScene(f, t) {
            \(scene)
            let light = sceneLight(\(sceneRef))
            let plots = plotsOf(\(sceneRef))
            ZStack {
                for p in plots key p.id {
                    ZStack {
                        Rect().frame(width: 10 + p.x, height: 10 + p.y).background(cropTint(\(sceneRef), p)).opacity(light).id("plot:" + p.id)
                        Text(p.crop + " " + str(p.stage)).opacity(light).id("plotlabel:" + p.id)
                        Rect().frame(width: 4, height: 4 + p.stage).offset(x: p.x, y: p.y).background(\(sceneRef).weather == "rain" ? "#0000FF" : "#FFFFFF")
                    }
                }
                for c in crowsOf(\(sceneRef)) key c.id {
                    Circle().frame(width: c.size, height: c.size).offset(x: c.x + t, y: c.y)
                }
                Text(ownerLabel(\(sceneRef))).id("owner")
            }
        }

        component FarmHud(f) {
            \(alias ? "let h = f" : "")
            let me = \(alias ? "h" : "f").me
            HStack {
                Text(hudCoins(\(alias ? "h" : "f"))).id("coins")
                Text(hudLevel(\(alias ? "h" : "f"))).id("level")
                Text(me?.name ?? "").id("name")
                Text(\(alias ? "h" : "f").weather).id("weather")
            }
        }

        component FarmWindow(f) {
            let items = catalogItems(f)
            VStack {
                Text(windowTitle(f)).id("title")
                ScrollView {
                    VStack {
                        for it, k in items key it[0] {
                            HStack {
                                Text(it[1]).id("item:" + it[0])
                                Text(str(it[2])).background(k == f.sel ? "#333333" : "#000000")
                                Text(rowMark(f, k)).id("mark:" + it[0])
                            }
                        }
                    }
                }
            }
        }

        """
    }

    static let plain = functions + components(alias: false) + """
    VStack {
        FarmScene(f: farm, t: now)
        FarmHud(f: farm)
        if farm.view == "shop" { FarmWindow(f: farm) }
    }
    """

    static let aliased = functions + components(alias: true) + """
    VStack {
        let shown = farm
        FarmScene(f: shown, t: now)
        FarmHud(f: shown)
        if shown.view == "shop" { FarmWindow(f: shown) }
    }
    """

    static let calm = functions + components(alias: false) + """
    func farmCalm(f) = [...f, "sel": nil, "hover": nil, "scroll": nil]

    VStack {
        let f3 = farmCalm(farm)
        FarmScene(f: f3, t: now)
        FarmHud(f: f3)
        if farm.view == "shop" { FarmWindow(f: farm) }
    }
    """

    static func state(plots: Int = 60, items: Int = 40, sel: Int = 0, coins: Int = 100, weather: String = "sun", stage: Int = 1, hover: Int = -1) -> Value {
        let crops = ["wheat", "corn", "beet"]
        let plotList: [Value] = (0..<plots).map { i in
            .record(["id": .string("p\(i)"), "x": .int(i % 10 * 12), "y": .int(i / 10 * 12), "crop": .string(crops[i % 3]), "stage": .int(i == 7 ? stage : 1 + i % 4)])
        }
        let crows: [Value] = (0..<6).map { i in .record(["id": .string("c\(i)"), "x": .int(i * 20), "y": .int(5), "size": .int(6 + i)]) }
        let catalog: [Value] = (0..<items).map { i in
            .record(["id": .string("i\(i)"), "name": .string("Item \(i)"), "price": .int(10 + i), "stock": .int(i % 7)])
        }
        let me: Value = .record(["id": .string("me"), "name": .string("Pepe"), "coins": .int(coins), "level": .int(4), "xp": .int(40), "inventory": .record(["seeds": .list([.string("wheat"), .string("corn")])])])
        return .record([
            "me": me,
            "owner": .string("me"),
            "plots": .list(plotList),
            "crows": .list(crows),
            "catalog": .record(["items": .list(catalog), "levelXp": .int(120)]),
            "view": .string("shop"),
            "weather": .string(weather),
            "season": .string("summer"),
            "sel": .int(sel),
            "hover": .int(hover),
            "scroll": .int(sel * 22),
        ])
    }

    static func runtime(_ source: String, _ initial: Value = state(), trust: LoomTrust = .app) throws -> LoomRustSession {
        let rt = try loomRuntime(source, state: ["farm": initial], trust: trust, encoded: true)
        _ = rt.flush()
        return rt
    }

    struct ViewState: Equatable {
        let depth: Int, node: Int32, style: Style, locals: [Value]
    }

    static func snapshot(_ rt: LoomRustSession) -> [ViewState] {
        var out: [ViewState] = []
        func visit(_ e: Element, _ depth: Int) {
            out.append(ViewState(depth: depth, node: e.node, style: e.storedStyle, locals: Array(e.locals)))
            for c in e.children { visit(c, depth + 1) }
        }
        visit(rt.root, 0)
        return out
    }

    static func evaluations(_ rt: LoomRustSession, _ change: () -> Void) -> Int {
        let before = rt.stats.evaluations
        change()
        _ = rt.flush()
        return rt.stats.evaluations - before
    }
}

final class ReactivityTests: XCTestCase {
    private func assertMatchesFresh(_ rt: LoomRustSession, _ source: String, _ state: Value, _ message: String, file: StaticString = #filePath, line: UInt = #line) throws {
        let fresh = try FarmShape.runtime(source, state)
        let a = FarmShape.snapshot(rt), b = FarmShape.snapshot(fresh)
        XCTAssertEqual(a.count, b.count, message, file: file, line: line)
        for (x, y) in zip(a, b) where x != y {
            XCTFail("\(message): \(x) != \(y)", file: file, line: line)
            return
        }
    }

    private func scrollCosts(_ source: String) throws -> [Int] {
        let rt = try FarmShape.runtime(source)
        var costs: [Int] = []
        for k in 1...5 {
            costs.append(FarmShape.evaluations(rt) { rt.set("farm", FarmShape.state(sel: k)) })
        }
        try assertMatchesFresh(rt, source, FarmShape.state(sel: 5), "after scrolling")
        return costs
    }

    func testFarmScrollCosts() throws {
        let plain = try scrollCosts(FarmShape.plain)
        let aliased = try scrollCosts(FarmShape.aliased)
        let calm = try scrollCosts(FarmShape.calm)
        print("farm scroll evaluations per event: plain \(plain) aliased \(aliased) calm \(calm)")
    }

    func testFarmScrollTime() throws {
        var lines: [String] = []
        for (name, source) in [("plain", FarmShape.plain), ("aliased", FarmShape.aliased), ("calm", FarmShape.calm)] {
            let rt = try FarmShape.runtime(source)
            let states = (0..<40).map { FarmShape.state(sel: $0) }
            for k in 0..<40 { rt.set("farm", states[k]); _ = rt.flush() }
            var best = Double.infinity
            var evaluations = 0
            for _ in 0..<5 {
                let before = rt.stats.evaluations
                let start = DispatchTime.now().uptimeNanoseconds
                for k in 0..<400 {
                    rt.set("farm", states[(k * 7 + 1) % 40])
                    _ = rt.flush()
                }
                let elapsed = Double(DispatchTime.now().uptimeNanoseconds - start) / 400 / 1000
                best = Swift.min(best, elapsed)
                evaluations = (rt.stats.evaluations - before) / 400
            }
            try assertMatchesFresh(rt, source, states[(399 * 7 + 1) % 40], "\(name) after the timed scroll")
            lines.append("\(name) \(evaluations) evaluations \(String(format: "%.1f", best)) us")
        }
        print("farm scroll per event: " + lines.joined(separator: ", "))
    }

    func testFarmChangesMatchAFreshRuntime() throws {
        for (name, source) in [("plain", FarmShape.plain), ("aliased", FarmShape.aliased), ("calm", FarmShape.calm)] {
            for trust in [LoomTrust.app, .untrusted] {
                let rt = try FarmShape.runtime(source, trust: trust)
                let steps: [(String, Value)] = [
                    ("sel", FarmShape.state(sel: 3)),
                    ("coins", FarmShape.state(sel: 3, coins: 250)),
                    ("weather", FarmShape.state(sel: 3, coins: 250, weather: "rain")),
                    ("stage", FarmShape.state(sel: 3, coins: 250, weather: "rain", stage: 9)),
                    ("hover", FarmShape.state(sel: 3, coins: 250, weather: "rain", stage: 9, hover: 4)),
                    ("plots", FarmShape.state(plots: 30, sel: 3, coins: 250, weather: "rain", stage: 9, hover: 4)),
                    ("items", FarmShape.state(plots: 30, items: 12, sel: 11, coins: 250, weather: "rain", stage: 9, hover: 4)),
                    ("all", FarmShape.state(plots: 61, items: 41, sel: 0, coins: 1, weather: "sun", stage: 2, hover: -1)),
                ]
                for (label, value) in steps {
                    rt.set("farm", value)
                    _ = rt.flush()
                    try assertMatchesFresh(rt, source, value, "\(name) \(trust) after \(label)")
                }
            }
        }
    }
}
