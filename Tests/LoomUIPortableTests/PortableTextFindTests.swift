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
            return Measurer()
        }

        func placedText(_ element: Element, revealed: Bool, by measurer: TextMeasurer) -> LoomShownText? {
            guard measurer is Measurer, element.textLayout != nil else { return nil }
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

    private func readRows(of view: LoomView, _ query: String = "needle", _ projection: LoomTextFindProjection = LoomTextFindProjection()) throws -> Int {
        let surface = surface(of: view), before = surface.projections.count
        _ = try finished(view, query, projection)
        return surface.projections.count - before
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
            let shown = try XCTUnwrap(view.element(id: "row_\(index)")), rects = view.rects(for: match), length = CGFloat("row \(index) ".count)
            XCTAssertEqual(rects, [CGRect(x: length * 10, y: shown.layoutFrameInRoot.minY, width: 60, height: 20)])
            XCTAssertTrue(view.bounds.contains(rects[0]), "\(rects)")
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
        XCTAssertEqual(view.rects(for: match).map(\.width), [110])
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
        XCTAssertEqual(view.activeTextSearches, 0)
    }

    func testAPlaceIsFoundAgainInTheNextSearch() throws {
        let view = try view(Self.rows), first = try finished(view, "needle"), place = try XCTUnwrap(first.location(of: first.matches[41]))
        view.publish("items", .list((0..<90).map { .int($0) }))
        view.updateNow()
        XCTAssertFalse(first.isCurrent)
        let next = try finished(view, "needle")
        XCTAssertEqual(next.matches.count, 90)
        XCTAssertEqual(next.match(at: place), next.matches[41])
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

    func testAMovedTextIsFoundWhereItIsDrawn() throws {
        let cut = try view("VStack(alignment: .leading) { VStack(alignment: .leading) { Text(\"needle\").offset(y: 40) }.frame(height: 20).clip() }").renderedTextSnapshot()
        XCTAssertTrue(cut.isComplete)
        XCTAssertTrue(cut.segments.isEmpty)
        let view = try view("VStack(alignment: .leading) { VStack(alignment: .leading) { Text(\"needle\").offset(y: 10).id(\"text\") }.offset(x: 5, y: 30).frame(height: 40).clip() }", height: 200)
        let match = try XCTUnwrap(view.renderedTextSnapshot().matches("needle").first), text = try XCTUnwrap(view.element(id: "text"))
        XCTAssertEqual(view.rects(for: match), [CGRect(x: text.layoutFrameInRoot.minX + 5, y: text.layoutFrameInRoot.minY + 40, width: 60, height: 20)])
    }

    func testATextThatAPathMovedIsFoundWhereItIsDrawn() throws {
        let view = try view("""
        ZStack(alignment: .topLeading) {
            ScrollView { Rect().frame(height: 2000).fillWidth() }.fillWidth().fillHeight().id("scroll")
            Text("moved").offset(y: 90).scrollPath(offset: 0, at: [0, 100], y: [90, 10])
            Text("faded").scrollPath(offset: 0, at: [0, 100], opacity: [0, 1]).opacity(0)
            Text("shrunk").scrollPath(offset: 0, at: [0, 100], scale: [1, 0.5])
        }.fillWidth().fillHeight()
        """, height: 200)
        func place(_ text: String) -> [CGRect]? { view.renderedTextSnapshot().matches(text).first.map(view.rects(for:)) }
        XCTAssertEqual(place("moved"), [CGRect(x: 0, y: 90, width: 50, height: 20)])
        XCTAssertNil(place("faded"))
        XCTAssertNotNil(place("shrunk"))
        view.scroll(try XCTUnwrap(view.element(id: "scroll")), toOffset: 100, animated: false)
        view.updateNow()
        XCTAssertEqual(place("moved"), [CGRect(x: 0, y: 10, width: 50, height: 20)])
        XCTAssertNotNil(place("faded"))
        XCTAssertNil(place("shrunk"))
    }

    func testAMovedTextIsScrolledIntoView() throws {
        let view = try view("ScrollView { VStack(alignment: .leading, spacing: 0) { Text(\"needle\").offset(y: 200)  Rect().frame(width: 10, height: 600) } }")
        let match = try XCTUnwrap(view.renderedTextSnapshot().matches("needle").first)
        XCTAssertTrue(view.rects(for: match).isEmpty)
        XCTAssertTrue(view.reveal(match))
        XCTAssertEqual(view.rects(for: try XCTUnwrap(view.renderedTextSnapshot().matches("needle").first)).map(\.size), [CGSize(width: 60, height: 20)])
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
        XCTAssertEqual(surface(of: view).projections.count, search.processedRows)
        XCTAssertTrue(surface(of: view).projections.allSatisfy { $0.images?("own") === picture && $0.images?("other") == nil })
    }

    func testTheNextQueryReadsOnlyTheRowsThatAreMissing() throws {
        let view = try view(Self.rows), list = try XCTUnwrap(view.runtime.lazyForEaches.first), surface = surface(of: view)
        view.onRenderedTextInvalidated = {}
        let first = try XCTUnwrap(view.makeTextSearch(in: list, query: "n"))
        while first.processedRows < 10 { first.advance(maximumRows: 1) }
        first.cancel()
        XCTAssertEqual(surface.projections.count, 10)
        XCTAssertEqual(try finished(view, "needle").matches.count, 100)
        XCTAssertEqual(surface.projections.count, 100)
        let last = try finished(view, "row 7"), found = Found(last)
        XCTAssertEqual(surface.projections.count, 100)
        XCTAssertEqual(found.places.count, 11)
        XCTAssertEqual(view.rects(for: try XCTUnwrap(last.reveal(last.matches[10]))).map(\.width), [50])
        view.onRenderedTextInvalidated = nil
        XCTAssertNil(view.textFindRows)
        XCTAssertEqual(Found(try finished(view, "row 7")), found)
        XCTAssertNil(view.textFindRows)
        XCTAssertEqual(surface.projections.count, 200)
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

    func testRowsBelongToTheirList() throws {
        let view = try view("ScrollView { VStack { List { for i in range(0, 3) key i { Text(\"one\") } }  List { for i in range(0, 3) key i { Text(\"two\") } } } }")
        view.onRenderedTextInvalidated = {}
        XCTAssertEqual(view.runtime.lazyForEaches.count, 2)
        for (list, found) in zip(view.runtime.lazyForEaches, [3, 0]) {
            let search = try XCTUnwrap(view.makeTextSearch(in: list, query: "one"))
            search.advance()
            XCTAssertEqual(search.status, .complete)
            XCTAssertEqual(search.matches.count, found)
        }
    }

    func testRowsAskTheAppForTheirWordsAgain() throws {
        let view = try view("state other = 0\nScrollView { List { for i in range(0, 4) key i { Text(i == 1 ? l10n(\"title\") : i == 2 ? l10n(\"title\", i) : \"row\") } } }")
        view.onRenderedTextInvalidated = {}
        var word = "one"
        let projection = LoomTextFindProjection(localize: { _, args in word + args.map(\.text).joined() })
        XCTAssertEqual(try readRows(of: view, "one", projection), 4)
        XCTAssertEqual(try readRows(of: view, "one", projection), 0)
        word = "two"
        XCTAssertEqual(try finished(view, "one", projection).matches.count, 0)
        XCTAssertEqual(try finished(view, "two2", projection).matches.count, 1)
        XCTAssertEqual(try readRows(of: view, "two", projection), 0)
        word = "one"
        XCTAssertEqual(try readRows(of: view, "one", projection), 2)
        XCTAssertEqual(try finished(view, "row").status, .incomplete)
        for other in [LoomTextFindProjection(localize: projection.localize, evaluate: { _, _ in nil }), LoomTextFindProjection(localize: projection.localize, image: { _ in nil })] {
            XCTAssertEqual(try readRows(of: view, "one", other), 4)
        }
        let search = try finished(view, "row", LoomTextFindProjection(localize: { key, args in view.publish("other", .int(1)); return projection.localize?(key, args) }))
        XCTAssertEqual(search.status, .invalidated)
        XCTAssertEqual(search.processedRows, 2)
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

    func testKeptRowsHaveALimit() throws {
        let view = try view(Self.rows), list = try XCTUnwrap(view.runtime.lazyForEaches.first)
        let rows = LoomLazyTextFindRows(of: list, on: LoomLazyTextFindBasis(of: list, scope: LoomTextFindScope(of: list, in: view.runtime), in: view))
        func keep(_ letters: Int, at index: Int, word: String = "", omissions: Set<LoomRenderedTextSnapshot.Omission> = []) -> Bool {
            let id = LoomRenderedTextID(generation: UUID(), index: 0), words = word.isEmpty ? [] : [LoomTextFindWord(key: "key", args: [], text: word)]
            let texts = LoomRenderedTextSnapshot(generation: id.generation, segments: [LoomRenderedTextSegment(id: id, text: "", sourceRange: NSRange(location: 0, length: letters))], omissions: omissions)
            rows.keep(LoomLazyTextFindRow(key: .int(index), texts: texts, paths: [[]], words: words, glyphs: letters), at: index)
            return rows.row(at: index, glyphs: letters, projection: LoomTextFindProjection(localize: { _, _ in word })) != nil
        }
        let half = LoomLazyTextFindRows.maximumSize / 2 - 128
        XCTAssertTrue(keep(half, at: 0))
        XCTAssertNil(rows.row(at: 0, glyphs: half - 1, projection: LoomTextFindProjection()))
        XCTAssertFalse(keep(half + 1, at: 1))
        XCTAssertFalse(keep(half - 64, at: 1, word: "a"))
        XCTAssertTrue(keep(half - 65, at: 1, word: "a"))
        XCTAssertFalse(keep(0, at: 2))
        XCTAssertFalse(keep(10, at: 1, omissions: [.limitExceeded]))
        XCTAssertTrue(keep(half, at: 1))
    }

    func testTheGlyphLimitHoldsForKeptRows() throws {
        let view = try view(Self.rows), limit = LoomLazyTextFindBuffer.initialGlyphBudget
        view.onRenderedTextInvalidated = {}
        XCTAssertEqual(try readRows(of: view), 100)
        let rows = try XCTUnwrap(view.textFindRows)
        for (glyphs, status, found, read) in [(limit, LoomLazyTextFindStatus.incomplete, 1, 0), (limit + 1, .complete, 100, 1)] {
            let row = try XCTUnwrap(rows.row(at: 0, glyphs: limit, projection: LoomTextFindProjection())), before = surface(of: view).projections.count
            rows.keep(LoomLazyTextFindRow(key: row.key, texts: row.texts, paths: row.paths, words: [], glyphs: glyphs), at: 0)
            let search = try finished(view, "needle")
            XCTAssertEqual(search.status, status)
            XCTAssertEqual(search.matches.count, found)
            XCTAssertEqual(surface(of: view).projections.count - before, read)
        }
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
            let loud = isLoud, projection = LoomTextFindProjection(localize: { key, _ in loud ? key.uppercased() : key }), query = random.pick(queries), before = surface.projections.count
            let found = Found(try finished(view, query, projection)), kept = view.textFindRows, read = surface.projections.count - before
            taken += found.rows - read
            view.onRenderedTextInvalidated = nil
            XCTAssertEqual(found, Found(try finished(view, query, projection)), "step \(step), \(query)")
            XCTAssertEqual(surface.projections.count - before - read, found.rows)
            view.onRenderedTextInvalidated = {}
            view.textFindRows = kept
        }
        XCTAssertGreaterThan(taken, 700)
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
