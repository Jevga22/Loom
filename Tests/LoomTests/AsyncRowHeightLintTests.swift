import Foundation
import LoomCompiler
import LoomCore
import XCTest

final class AsyncRowHeightLintTests: XCTestCase {
    private func libraries() -> LoomLibraries {
        LoomLibraries.standard.merged(with: LoomLibraries([LoomLibrary(name: "sample", summary: "Test requests", functions: [
            LoomFunction("fetch", ["id"], kind: .async, returnType: "string", summary: "Fetch a value."),
            LoomFunction("cached", [], kind: .source, returnType: "string", summary: "Read a value.")
        ])]))
    }

    private let loading = "Rect().frame(height: 24).onAppear { result = await sample.fetch(row) }"
    private let loaded = "Rect().frame(height: 64)"

    private func document(_ body: String, container: String = "List(spacing: 0)", state: String = "state result = nil", loopModifier: String = "") -> String {
        """
        import sample
        state rows = [1, 2]
        \(state)
        ScrollView {
            \(container) {
                for row in rows key row {
                    \(body)
                }\(loopModifier)
            }
        }.frame(height: 200)
        """
    }

    func testIndependentRecordRepliesChangeOnlyTheirOwnRow() throws {
        let libs = libraries()
        var requests: [Int: LoomCall] = [:]
        libs.implementAsync("sample.fetch") { args, call in
            if let key = args.first?.asInt { requests[key] = call }
        }
        let body = "if result[row] == nil { Rect().frame(height: 24).onAppear { result[row] = await sample.fetch(row) } } else { \(loaded) }"
        let doc = try LoomCompiler.compile(document(body, state: "state result = [:]"), libraries: libs)
        let session = LoomLayoutSession(document: doc, measurer: FixedMeasurer(), libraries: libs, trust: .app, visibleRowsOnly: true)
        let viewport = CGSize(width: 180, height: 200)
        _ = session.layout(in: viewport)
        let rows = try XCTUnwrap(session.runtime.lazyForEaches.first)
        XCTAssertEqual(rows.rowHeightList, [24, 24])
        _ = session.runAppearanceHandlers()
        XCTAssertEqual(Set(requests.keys), [1, 2])
        try XCTUnwrap(requests[2]).reply(.string("second"))
        let deadline = Date().addingTimeInterval(1)
        while session.runtime.value(of: "result") == .record(LoomRecord()) && Date() < deadline {
            RunLoop.main.run(until: Date().addingTimeInterval(0.005))
        }
        _ = session.layout(in: viewport)
        XCTAssertEqual(rows.rowHeightList, [24, 64])
        try XCTUnwrap(requests[1]).reply(.string("first"))
        let nextDeadline = Date().addingTimeInterval(1)
        while session.runtime.value(of: "result") != .record(LoomRecord(["1": .string("first"), "2": .string("second")])) && Date() < nextDeadline {
            RunLoop.main.run(until: Date().addingTimeInterval(0.005))
        }
        _ = session.layout(in: viewport)
        XCTAssertEqual(rows.rowHeightList, [64, 64])
        XCTAssertEqual(session.runtime.value(of: "result"), .record(LoomRecord(["1": .string("first"), "2": .string("second")])))
    }

    func testActualDelayedRequestChangesTheBadRowButNotTheReservedRow() throws {
        let conditional = "if result == nil { \(loading) } else { \(loaded) }"
        let viewport = CGSize(width: 180, height: 200)
        for (body, initial) in [(conditional, 24.0), ("ZStack { \(conditional) }.frame(height: 64)", 64.0)] {
            let libs = libraries()
            var requests: [LoomCall] = []
            libs.implementAsync("sample.fetch") { _, call in requests.append(call) }
            let doc = try LoomCompiler.compile(document(body), libraries: libs)
            let session = LoomLayoutSession(document: doc, measurer: FixedMeasurer(), libraries: libs, trust: .app, visibleRowsOnly: true)
            _ = session.layout(in: viewport)
            let rows = try XCTUnwrap(session.runtime.lazyForEaches.first)
            XCTAssertEqual(rows.rowHeightList, [CGFloat(initial), CGFloat(initial)])
            _ = session.runAppearanceHandlers()
            XCTAssertFalse(requests.isEmpty)
            XCTAssertEqual(session.runtime.value(of: "result"), .null)
            for call in requests { call.reply(.string("ready")) }
            let deadline = Date().addingTimeInterval(1)
            while session.runtime.value(of: "result") == .null && Date() < deadline {
                RunLoop.main.run(until: Date().addingTimeInterval(0.005))
            }
            XCTAssertEqual(session.runtime.value(of: "result"), .string("ready"))
            _ = session.layout(in: viewport)
            XCTAssertEqual(rows.rowHeightList, [64, 64])
        }
    }
}
