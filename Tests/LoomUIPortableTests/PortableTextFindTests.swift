#if LOOM_PORTABLE
import Foundation
import LoomCompiler
import LoomCore
@testable import LoomNavigation
@testable import LoomUI
import XCTest

final class PortableTextFindTests: XCTestCase {
    private static let glyph = CGSize(width: 10, height: 20)

    private final class Measurer: TextMeasurer {
        let isSearch: Bool
        init(isSearch: Bool = false) { self.isSearch = isSearch }

        func measureText(_ element: Element, maxWidth: CGFloat) -> CGSize {
            element.textLayout = element
            return CGSize(width: min(maxWidth, CGFloat(element.textRuns.string.utf16.count) * glyph.width), height: glyph.height)
        }

        func imageSize(_ element: Element) -> CGSize { .zero }
    }

    private final class Surface: TestSurface, LoomViewSurface {
        var revealed: Set<ObjectIdentifier> = []
        var highlights: [LoomTextHighlight] = []
        var projections: [LoomTheme] = []

        init(_ request: LoomViewSurfaceRequest) { super.init(request, measurer: Measurer(), visibleRowsOnly: true) }

        func report(to view: LoomRuntimeDelegate) { session.runtime.delegate = view }
        func revealsText(of element: Element) -> Bool { revealed.contains(ObjectIdentifier(element)) }
        func highlight(_ highlights: [LoomTextHighlight]) { self.highlights = highlights }

        func textMeasurer(_ theme: LoomTheme) -> TextMeasurer? {
            projections.append(theme)
            return Measurer(isSearch: true)
        }

        func placedText(_ element: Element, revealed: Bool, by measurer: TextMeasurer) -> LoomShownText? {
            guard let measurer = measurer as? Measurer, element.textLayout != nil else { return nil }
            let text = element.textRuns, shown = revealed ? [] : text.rich.spoilers
            let glyphs = (0..<text.string.utf16.count).filter { unit in !shown.contains { NSLocationInRange(unit, $0) } }.map { unit in
                LoomShownText.Glyph(range: NSRange(location: unit, length: 1), rect: CGRect(origin: CGPoint(x: CGFloat(unit) * glyph.width, y: 0), size: glyph), line: 0)
            }
            return LoomShownText(string: text.string, glyphs: glyphs)
        }
    }

    override func setUp() { LoomView.makeSurface = { Surface($0) } }
    override func tearDown() { LoomView.makeSurface = nil }

    private func view(_ source: String, height: CGFloat = 100) throws -> LoomView {
        LoomView(document: try LoomCompiler.compile(source, trust: .app), frame: CGRect(x: 0, y: 0, width: 360, height: height), trust: .app, startsSources: false)
    }

    private func surface(of view: LoomView) -> Surface { view.surface as! Surface }

    private func finished(_ view: LoomView, _ query: String, _ projection: LoomTextFindProjection = LoomTextFindProjection()) throws -> LoomLazyTextSearch {
        let list = try XCTUnwrap(view.runtime.lazyForEaches.first { $0.layoutParent?.kind == .list })
        let search = try XCTUnwrap(view.makeTextSearch(in: list, query: query, projection: projection))
        while search.status == .searching { search.advance() }
        return search
    }

    private struct Found: Equatable {
        let status: LoomLazyTextFindStatus, rows: Int, places: [LoomTextFindLocation?]

        init(_ search: LoomLazyTextSearch) { (status, rows, places) = (search.status, search.processedRows, search.matches.map(search.location)) }
    }

    private func rects(of match: LoomRenderedTextMatch, in view: LoomView) -> [CGRect] { view.foundMarks([match])?.flatMap(\.normal) ?? [] }

    private func readRows(of view: LoomView, _ query: String = "needle", _ projection: LoomTextFindProjection = LoomTextFindProjection()) throws -> Int {
        try finished(view, query, projection).readRows
    }

    private static let rows = """
    state items = range(0, 100)
    state value = "old"
    ScrollView { List(spacing: 0) {
        for i in items key i {
            VStack(alignment: .leading) { Text("row \\(i) Needle \\(value)").id("row_\\(i)") }.frame(height: 32)
        }
    } }.id("scroll")
    """

    func testASearchReadsRowsThatWereNeverBuilt() throws {
        let view = try view(Self.rows), list = try XCTUnwrap(view.runtime.lazyForEaches.first)
        let built = list.children.map(ObjectIdentifier.init), count = view.runtime.liveElements
        let search = try XCTUnwrap(view.makeTextSearch(in: list, query: "needle"))
        search.advance(maximumRows: 1)
        XCTAssertEqual(search.processedRows, 1)
        XCTAssertEqual(search.status, .searching)
        while search.status == .searching { search.advance() }
        XCTAssertEqual(search.status, .complete)
        XCTAssertEqual(search.matches.count, 100)
        XCTAssertEqual(view.runtime.liveElements, count)
        XCTAssertEqual(list.children.map(ObjectIdentifier.init), built)
        XCTAssertFalse(view.hasPendingUpdate)
        XCTAssertNil(view.element(id: "row_99"))
    }

    func testAFoundRowIsBuiltAndScrolledIntoView() throws {
        let view = try view(Self.rows), search = try finished(view, "needle")
        for index in [99, 0, 50] {
            let match = try XCTUnwrap(search.reveal(search.matches[index]), "row \(index)")
            let shown = try XCTUnwrap(view.element(id: "row_\(index)")), rects = rects(of: match, in: view), length = CGFloat("row \(index) ".count)
            XCTAssertEqual(rects, [CGRect(x: length * 10, y: 0, width: 60, height: 20)])
            XCTAssertTrue(view.bounds.contains(rects[0].offsetBy(dx: 0, dy: shown.layoutFrameInRoot.minY)), "\(rects)")
            XCTAssertTrue(search.isCurrent)
        }
        XCTAssertTrue(surface(of: view).session.keptElements.isEmpty)
    }

    func testAMatchInAStripScrollsBothWays() throws {
        let view = try view("""
        ScrollView { List(spacing: 0) {
            for i in range(0, 40) key i {
                VStack(alignment: .leading) {
                    Text("header \\(i)")
                    ScrollView(.horizontal) {
                        HList { for table in [i] key table {
                            ZStack(alignment: .topLeading) { Text("cell target \\(i)").margin(leading: 800) }.frame(width: 1000, height: 40)
                        } }
                    }.frame(height: 40).id("table_\\(i)")
                }
            }
        } }
        """)
        let search = try finished(view, "cell target")
        XCTAssertEqual(search.status, .complete)
        XCTAssertEqual(search.matches.count, 40)
        let match = try XCTUnwrap(search.reveal(search.matches[39]))
        XCTAssertGreaterThan(try XCTUnwrap(view.element(id: "table_39")).scrollOffset.x, 0)
        XCTAssertEqual(rects(of: match, in: view).map(\.width), [110])
        XCTAssertNotNil(search.reveal(search.matches[0]))
    }

    func testAChangeEndsTheSearch() throws {
        let view = try view(Self.rows)
        let state = try finished(view, "old")
        view.publish("value", "new")
        XCTAssertFalse(state.isCurrent)
        view.updateNow()
        XCTAssertEqual(state.status, .invalidated)
        XCTAssertTrue(state.matches.isEmpty)

        let hidden = try finished(view, "new")
        view.setInteractionHidden(true, id: "row_0")
        XCTAssertFalse(hidden.isCurrent)
        XCTAssertNil(view.makeTextSearch(in: try XCTUnwrap(view.runtime.lazyForEaches.first), query: "new"))
        view.setInteractionHidden(false, id: "row_0")

        let resized = try finished(view, "new")
        view.frame.size.width = 200
        XCTAssertFalse(resized.isCurrent)

        let cancelled = try finished(view, "new")
        cancelled.cancel()
        XCTAssertEqual(cancelled.status, .cancelled)
    }

    func testASearchHoldsTheSelectedRowUntilItIsCancelledOrInvalidated() throws {
        let view = try view(Self.rows)
        let cancelled = try finished(view, "old")
        XCTAssertEqual(view.activeTextSearches, 1)
        cancelled.cancel()
        cancelled.cancel()
        XCTAssertEqual(view.activeTextSearches, 0)

        let invalidated = try finished(view, "old")
        XCTAssertEqual(view.activeTextSearches, 1)
        view.publish("value", "new")
        XCTAssertFalse(invalidated.isCurrent)
        XCTAssertEqual(view.activeTextSearches, 0)
        view.updateNow()

        var released: LoomLazyTextSearch? = try finished(view, "new")
        XCTAssertEqual(view.activeTextSearches, 1)
        released = nil
        XCTAssertNil(released)
        XCTAssertEqual(view.activeTextSearches, 0)
    }

    func testACancelledOrInvalidatedSearchIsDroppedByThePageWhileItIsStillHeld() throws {
        let view = try view(Self.rows), page = try XCTUnwrap(view.pageToFind())
        func knows(_ id: Int) -> Bool { page.observe([.string("findRows"), .int(id), .int(0)]) != nil }
        let cancelled = try finished(view, "old")
        XCTAssertTrue(knows(cancelled.id))
        cancelled.cancel()
        XCTAssertFalse(knows(cancelled.id))
        let invalidated = try finished(view, "old")
        XCTAssertTrue(knows(invalidated.id))
        view.publish("value", "new")
        XCTAssertFalse(invalidated.isCurrent)
        view.updateNow()
        XCTAssertFalse(knows(invalidated.id))
    }

    func testASpoilerIsFoundOnlyAfterItWasRevealed() throws {
        let view = try view("""
        ScrollView { List(spacing: 0) { for i in range(0, 3) key i {
            Text(spans: [["text": "before "], ["text": "secret", "spoiler": true]]).id("row_\\(i)")
        } } }
        """)
        let covered = try finished(view, "secret")
        XCTAssertEqual(covered.status, .complete)
        XCTAssertTrue(covered.matches.isEmpty)
        XCTAssertTrue(view.renderedTextSnapshot().matches("secret").isEmpty)
        surface(of: view).revealed = [ObjectIdentifier(try XCTUnwrap(view.element(id: "row_1")))]
        view.spoilersDidChange()
        XCTAssertFalse(covered.isCurrent)
        XCTAssertEqual(try finished(view, "secret").matches.count, 1)
        XCTAssertEqual(view.renderedTextSnapshot().matches("secret").count, 1)
    }

    func testSecretsAndHiddenTextsAreNotRead() throws {
        let view = try view("""
        VStack(alignment: .leading) {
            Text("needle shown")
            Text("needle hidden").hidden(true)
            Text("needle clear").opacity(0)
            Text("").secretText("needle")
            VStack(alignment: .leading) { Text("cut needle") }.frame(width: 70, height: 20).clip()
        }
        """)
        let snapshot = view.renderedTextSnapshot()
        XCTAssertTrue(snapshot.isComplete)
        XCTAssertEqual(snapshot.segments.map(\.text), ["needle shown", "cut nee"])
        XCTAssertTrue(view.isCurrent(snapshot))
        view.updateNow()
        XCTAssertFalse(view.isCurrent(snapshot))
    }

    func testAScrollInsideTheBuiltRowsRaisesTheNotice() throws {
        let view = try view("ScrollView { VStack(alignment: .leading) { Text(\"needle\")  Rect().frame(width: 10, height: 400) } }.id(\"scroll\")")
        var calls = 0
        view.onRenderedTextInvalidated = { calls += 1 }
        let snapshot = view.renderedTextSnapshot()
        view.advanceScrolling()
        XCTAssertTrue(view.isCurrent(snapshot))
        try XCTUnwrap(view.element(id: "scroll")).scrollOffset.y = 4
        view.advanceScrolling()
        XCTAssertFalse(view.isCurrent(snapshot))
        view.advanceScrolling()
        awaitMain()
        XCTAssertEqual(calls, 1)
    }

    func testASearchMeasuresWithItsOwnImages() throws {
        let view = try view(Self.rows), list = try XCTUnwrap(view.runtime.lazyForEaches.first)
        let picture = try XCTUnwrap(LoomBitmap.image([0, 0, 0, 255], width: 1, height: 1, bytesPerRow: 4, space: LoomRasterSpace.sRGB))
        let search = try XCTUnwrap(view.makeTextSearch(in: list, query: "needle", projection: LoomTextFindProjection(image: { $0 == "own" ? picture : nil })))
        search.advance()
        XCTAssertGreaterThan(search.processedRows, 0)
        XCTAssertEqual(surface(of: view).projections.count, 1)
        XCTAssertTrue(surface(of: view).projections.allSatisfy { $0.images?("own") === picture && $0.images?("other") == nil })
    }

    func testTheNextQueryReadsOnlyTheRowsThatAreMissing() throws {
        let view = try view(Self.rows), list = try XCTUnwrap(view.runtime.lazyForEaches.first)
        view.onRenderedTextInvalidated = {}
        let first = try XCTUnwrap(view.makeTextSearch(in: list, query: "n"))
        while first.processedRows < 10 { first.advance(maximumRows: 1) }
        first.cancel()
        XCTAssertEqual(first.readRows, 10)
        let second = try finished(view, "needle")
        XCTAssertEqual(second.matches.count, 100)
        XCTAssertEqual(second.readRows, 90)
        let last = try finished(view, "row 7"), found = Found(last)
        XCTAssertEqual(last.readRows, 0)
        XCTAssertEqual(found.places.count, 11)
        XCTAssertEqual(rects(of: try XCTUnwrap(last.reveal(last.matches[10])), in: view).map(\.width), [50])
        view.onRenderedTextInvalidated = nil
        XCTAssertNil(view.renderedTextState?.rows)
        let alone = try finished(view, "row 7")
        XCTAssertEqual(Found(alone), found)
        XCTAssertNil(view.renderedTextState?.rows)
        XCTAssertEqual(alone.readRows, 100)
    }

    func testRowsAreReadAgainWhenTheirTextCanChange() throws {
        let view = try view("state other = 0\n" + Self.rows), list = try XCTUnwrap(view.runtime.lazyForEaches.first)
        var context = LoomUIContext(theme: .dark, localize: { $0 })
        view.onRenderedTextInvalidated = {}
        XCTAssertEqual(try readRows(of: view), 100)
        for change in [{}, { view.publish("other", .int(1)) }, { view.publish("value", "old") }] {
            change()
            view.updateNow()
            XCTAssertEqual(try readRows(of: view), 0)
        }
        let changes: [(String, () -> Void)] = [
            ("text", { view.publish("value", "new") }), ("order", { XCTAssertTrue(view.runtime.moveRow(list, from: 0, to: 5)) }), ("width", { view.frame.size.width = 300 }),
            ("theme", { view.theme = .dark }), ("scale", { view.layoutEngine.scale = 3 }), ("fonts", { LoomTextMetrics.setHostFonts(nil) }), ("spoilers", { view.spoilersDidChange() }),
            ("locale", { context.locale = Locale(identifier: "ru_RU"); view.update(context: context) }),
            ("time zone", { context.timeZone = TimeZone(identifier: "Asia/Tokyo"); view.update(context: context) })
        ]
        for (name, change) in changes {
            change()
            view.updateNow()
            XCTAssertEqual(try readRows(of: view), 100, name)
            XCTAssertEqual(try readRows(of: view), 0, name)
        }
    }

    func testRowsAreReadAgainWhenTheirListGivesThemSomethingElse() throws {
        var given: [String: Value] = ["rows": .list(["a", "b"]), "local": "c", "size": .int(12), "ink": "#000000ff"]
        let libraries = LoomLibraries([LoomLibrary(name: "probe", summary: "", functions: [LoomFunction("give", ["name"], access: .app, summary: "")])])
        libraries.implement("probe.give") { given[$0[0].text] ?? .null }
        var context = LoomUIContext(theme: .light, localize: { $0 })
        context.libraries = libraries
        let view = LoomView(document: try LoomCompiler.compile("""
        import probe
        ScrollView {
            let local = probe.give("local")
            List { for row in probe.give("rows") key row { Text(row + local) } }
        }.font(size: probe.give("size")).foreground(probe.give("ink"))
        """, libraries: libraries, trust: .app), context: context, frame: CGRect(x: 0, y: 0, width: 360, height: 100), trust: .app, startsSources: false)
        view.onRenderedTextInvalidated = {}
        XCTAssertEqual(try readRows(of: view), 2)
        for (name, value) in ["rows": .list(["a", "d"]), "local": "e", "size": .int(14), "ink": "#ff0000ff"] as [String: Value] {
            given[name] = value
            view.runtime.refreshEnvironment()
            view.updateNow()
            XCTAssertEqual(try readRows(of: view), 2, name)
            XCTAssertEqual(try readRows(of: view), 0, name)
        }
        XCTAssertEqual(try finished(view, "de").matches.count, 1)
    }

    func testAListWithRowResourcesCannotBeSearched() throws {
        let view = try view(Self.rows.replacingOccurrences(of: "range(0, 100)", with: "[]")), list = try XCTUnwrap(view.runtime.lazyForEaches.first)
        XCTAssertNotNil(view.makeTextSearch(in: list, query: "needle"))
        XCTAssertTrue(view.runtime.bindLazyRowResources(to: list, prepare: { _, _ in }, retire: { _ in }))
        XCTAssertNil(view.makeTextSearch(in: list, query: "needle"))
    }

    func testRowsAskTheAppForTheirWordsAgain() throws {
        let view = try view("state other = 0\nScrollView { List { for i in range(0, 4) key i { Text(i == 1 ? l10n(\"title\") : i == 2 ? l10n(\"title\", i) : \"row\") } } }")
        view.onRenderedTextInvalidated = {}
        var word = "one"
        let projection = LoomTextFindProjection(localize: { _, args in word + args.map(\.text).joined() })
        XCTAssertEqual(try readRows(of: view, "one", projection), 4)
        XCTAssertEqual(try readRows(of: view, "one", projection), 2)
        word = "two"
        XCTAssertEqual(try finished(view, "one", projection).matches.count, 0)
        XCTAssertEqual(try finished(view, "two2", projection).matches.count, 1)
        XCTAssertEqual(try finished(view, "row").status, .incomplete)
        for other in [LoomTextFindProjection(localize: projection.localize, evaluate: { _, _ in nil }), LoomTextFindProjection(localize: projection.localize, image: { _ in nil })] {
            XCTAssertEqual(try readRows(of: view, "one", other), 4)
        }
        let search = try XCTUnwrap(view.makeTextSearch(query: "row", projection: projection))
        search.advance(maximumRows: 1)
        XCTAssertEqual(search.status, .searching)
        view.publish("other", .int(1))
        search.advance()
        XCTAssertEqual(search.status, .invalidated)
        XCTAssertEqual(search.processedRows, 1)
    }

    func testARowWithAnOpenSpoilerIsReadAgain() throws {
        let view = try view("""
        ScrollView { List(spacing: 0) { for i in range(0, 3) key i {
            Text(spans: [["text": "before "], ["text": "secret", "spoiler": true]]).id("row_\\(i)")
        } } }
        """)
        view.onRenderedTextInvalidated = {}
        XCTAssertTrue(try finished(view, "secret").matches.isEmpty)
        surface(of: view).revealed = [ObjectIdentifier(try XCTUnwrap(view.element(id: "row_1")))]
        view.spoilersDidChange()
        XCTAssertEqual(try finished(view, "secret").matches.count, 1)
        XCTAssertEqual(try readRows(of: view), 1)
        surface(of: view).revealed = []
        XCTAssertTrue(try finished(view, "secret").matches.isEmpty)
        XCTAssertEqual(try readRows(of: view), 0)
    }

    private struct Seeded: RandomNumberGenerator {
        var state: UInt64

        mutating func next() -> UInt64 {
            state = state &* 6364136223846793005 &+ 1442695040888963407
            return state ^ state >> 29
        }

        mutating func pick<T>(_ values: [T]) -> T { values[Int.random(in: values.indices, using: &self)] }

        mutating func row(_ id: Int) -> Value {
            let words = ["the", "meeting", "naïve", "привет", "😀", "e\u{301}cole", "שלום"]
            let spans = (0..<pick([1, 2, 3])).map { _ in Value.record(["text": .string("\(pick(words)) \(pick(words)) "), "spoiler": .bool(pick([true, false, false]))]) }
            return .record(["id": .int(id), "titled": .bool(pick([true, false])), "spans": .list(spans)])
        }
    }

    func testKeptRowsGiveTheSamePlacesAsRowsThatAreReadAgain() throws {
        var random = Seeded(state: 0xF1D)
        let view = try view("""
        state rows = []
        state word = "one"
        state open = -1
        state other = 0
        ScrollView { List(spacing: 4) {
            for row in rows key row.id {
                VStack(alignment: .leading) {
                    if row.titled { Text(l10n("title") + " " + word) }
                    HStack { Text("\\(row.id)")  Text(spans: row.spans).id("row_\\(row.id)") }
                    if open == row.id { Text("opened late") }
                }
            }
        } }.id("scroll")
        """), surface = surface(of: view), queries = ["e", "me", "meeting", "é", "привет", "😀", "title", "TITLE one", "two", "late", "1", "none"]
        view.onRenderedTextInvalidated = {}
        var rows = (0..<12).map { random.row($0) }, opened: Element?, isLoud = false, taken = 0
        for step in 0..<200 {
            let index = Int.random(in: rows.indices, using: &random)
            switch step == 0 ? 0 : Int.random(in: 0..<16, using: &random) {
            case 0:
                rows[index] = random.row(index)
                view.publish("rows", .list(rows))
            case 1:
                if rows.count > 8 { rows.remove(at: index) } else { rows.insert(random.row(100 + step), at: index) }
                view.publish("rows", .list(rows))
            case 2: XCTAssertTrue(view.runtime.moveRow(try XCTUnwrap(view.runtime.lazyForEaches.first), from: index, to: rows.count - 1 - index) || index == rows.count - 1 - index)
            case 3: view.publish("word", .string(random.pick(["one", "two"])))
            case 4: view.publish("open", .int(random.pick([-1, index])))
            case 5: view.publish("other", .int(step))
            case 6: view.frame.size.width = random.pick([240, 300, 360])
            case 7: view.theme = random.pick([.light, .dark])
            case 8: view.element(id: "scroll")?.scrollOffset.y = random.pick([0, 40, 200])
            case 9: isLoud.toggle()
            case 10:
                opened = view.element(id: "row_\(index)")
                surface.revealed = opened.map { [ObjectIdentifier($0)] } ?? []
                view.spoilersDidChange()
            case 11: surface.revealed = []
            default: break
            }
            view.updateNow()
            let loud = isLoud, projection = LoomTextFindProjection(localize: { key, _ in loud ? key.uppercased() : key }), query = random.pick(queries)
            func texts() throws -> (Found, Int) { let search = try finished(view, query, projection); return (Found(search), search.readRows) }
            let (found, read) = try texts(), kept = view.renderedTextState?.rows
            view.onRenderedTextInvalidated = nil
            let (again, all) = try texts()
            XCTAssertEqual(found, again, "step \(step), \(query)")
            XCTAssertLessThanOrEqual(read, all)
            taken += all - read
            view.onRenderedTextInvalidated = {}
            view.renderedTextState?.rows = kept
        }
        XCTAssertGreaterThan(taken, 600)
    }

    func testNextBuildsARowWithALineLimitBeforeItPassesIt() throws {
        let view = try view("""
        ScrollView { List(spacing: 0) { for i in range(0, 100) key i {
            VStack { if i == 0 || i == 99 { Text("needle") } else { if i == 50 { Text("needle far").lineLimit(1) } else { Text("row") } } }.frame(height: 30)
        } } }
        """)
        let search = try finished(view, "needle"), known = search.matches
        XCTAssertEqual(known.count, 2)
        XCTAssertEqual(search.match(after: nil), known[0])
        let passed = try XCTUnwrap(search.match(after: known[0]))
        XCTAssertEqual(search.matches.count, 3)
        XCTAssertEqual(passed, search.matches[1])
        XCTAssertEqual([search.matches[0], search.matches[2]], known)
        XCTAssertEqual(search.match(after: passed), known[1])
        XCTAssertEqual(search.match(after: known[1], forward: false), passed)
        XCTAssertNotNil(search.reveal(passed))
    }

    func testMarksBelongToTheirTextAndFollowTheSelection() throws {
        let view = try view("VStack(alignment: .leading, spacing: 0) { Text(\"one two one\").id(\"a\")  Text(\"one\").id(\"b\") }")
        let snapshot = view.renderedTextSnapshot(), matches = snapshot.matches("one"), surface = surface(of: view)
        let color = LoomColor(red: 1, green: 0, blue: 0, alpha: 0.2), selected = LoomColor(red: 1, green: 0, blue: 0, alpha: 0.4)
        XCTAssertEqual(matches.count, 3)
        XCTAssertTrue(view.setFindHighlights(matches, selected: matches[1], color: color, selectedColor: selected))
        XCTAssertEqual(surface.highlights.map(\.element.style.id), ["a", "a", "b"])
        XCTAssertEqual(surface.highlights.map(\.rects), [[CGRect(x: 0, y: 0, width: 30, height: 20)], [CGRect(x: 80, y: 0, width: 30, height: 20)], [CGRect(x: 0, y: 0, width: 30, height: 20)]])
        XCTAssertEqual(surface.highlights.map(\.color), [color, selected, color])
        view.clearFindHighlights()
        XCTAssertTrue(surface.highlights.isEmpty)
        view.updateNow()
        XCTAssertFalse(view.setFindHighlights(matches, color: color, selectedColor: selected))
        XCTAssertTrue(surface.highlights.isEmpty)
    }

    func testOldMatchesHaveNoPlaceOnceTheStateChanges() throws {
        let view = try view("state value = \"old target\"\nVStack { Text(value) }")
        let match = try XCTUnwrap(view.renderedTextSnapshot().matches("target").first), color = LoomColor(red: 1, green: 0, blue: 0, alpha: 1)
        XCTAssertFalse(rects(of: match, in: view).isEmpty)
        XCTAssertTrue(view.reveal(match))
        view.isHidden = true
        XCTAssertTrue(rects(of: match, in: view).isEmpty)
        XCTAssertFalse(view.reveal(match))
        view.isHidden = false
        XCTAssertFalse(rects(of: match, in: view).isEmpty)
        view.runtime.set("value", .string("new text"))
        XCTAssertTrue(view.hasPendingUpdate)
        XCTAssertTrue(rects(of: match, in: view).isEmpty)
        XCTAssertFalse(view.reveal(match))
        XCTAssertFalse(view.setFindHighlights([match], color: color, selectedColor: color))
        view.updateNow()
        XCTAssertFalse(view.reveal(match))
        XCTAssertTrue(view.renderedTextSnapshot().matches("target").isEmpty)
    }

    func testTheHostHearsOnceAndOldMarksGoWithItsAnswer() throws {
        let view = try view("VStack { Text(\"one\") }"), surface = surface(of: view), color = LoomColor(red: 1, green: 0, blue: 0, alpha: 1)
        var calls = 0
        view.onRenderedTextInvalidated = { calls += 1 }
        XCTAssertTrue(view.setFindHighlights(view.renderedTextSnapshot().matches("one"), color: color, selectedColor: color))
        view.updateNow()
        view.renderedRowsDidChange()
        XCTAssertEqual(surface.highlights.count, 1)
        awaitMain()
        XCTAssertEqual(calls, 1)
        XCTAssertTrue(surface.highlights.isEmpty)
        view.onRenderedTextInvalidated = nil
        XCTAssertTrue(view.setFindHighlights(view.renderedTextSnapshot().matches("one"), color: color, selectedColor: color))
        view.updateNow()
        XCTAssertTrue(surface.highlights.isEmpty)
    }

    func testMarksSetBeforeTheNoticeStay() throws {
        let view = try view("VStack { Text(\"one\") }"), surface = surface(of: view), color = LoomColor(red: 1, green: 0, blue: 0, alpha: 1)
        var calls = 0
        view.onRenderedTextInvalidated = { calls += 1 }
        XCTAssertTrue(view.setFindHighlights(view.renderedTextSnapshot().matches("one"), color: color, selectedColor: color))
        view.updateNow()
        XCTAssertTrue(view.setFindHighlights(view.renderedTextSnapshot().matches("one"), color: color, selectedColor: color))
        awaitMain()
        XCTAssertEqual(calls, 1)
        XCTAssertEqual(surface.highlights.count, 1)
    }

    func testASurfaceWithoutTextGivesNoWholeResult() throws {
        LoomView.makeSurface = nil
        let view = try view(Self.rows)
        view.updateNow()
        XCTAssertFalse(view.hasPendingUpdate)
        XCTAssertFalse(view.renderedTextSnapshot().isComplete)
        XCTAssertEqual(try finished(view, "needle").status, .incomplete)
    }
}
#endif
