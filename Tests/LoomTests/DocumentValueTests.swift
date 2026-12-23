import XCTest
@testable import LoomCompiler
@testable import LoomCore

final class DocumentValueTests: XCTestCase {
    private static let source = """
    state table = []
    func entry(i) = ["shown": i % 2 == 1, "width": 16 + i]
    on load() {
        table = map(range(8), i => entry(i))
    }
    VStack {}
    """

    private func document() throws -> Document {
        try Document(data: LoomCompiler.compile(Self.source).encoded())
    }

    private func widths(_ value: Value?) -> [Int] {
        (value?.asList ?? []).map { entry in
            guard case let .record(fields) = entry else { return -1 }
            return fields["width"]?.asInt ?? -1
        }
    }

    func testPrefetchComputesTheHandlerResultOffTheMainThread() throws {
        let document = try document()
        let computedOnMain = NSLock()
        var threads: [Bool] = []
        let table = LoomDocumentValue(document: { document }, handler: "load", value: "table") { value -> [Int] in
            computedOnMain.lock()
            threads.append(Thread.isMainThread)
            computedOnMain.unlock()
            return self.widths(value)
        }
        XCTAssertFalse(table.isReady)
        table.prefetch()
        table.prefetch()
        let deadline = Date().addingTimeInterval(5)
        while !table.isReady, Date() < deadline {
            Thread.sleep(forTimeInterval: 0.001)
        }
        XCTAssertTrue(table.isReady)
        XCTAssertEqual(table.value, [16, 17, 18, 19, 20, 21, 22, 23])
        XCTAssertEqual(table.value, [16, 17, 18, 19, 20, 21, 22, 23])
        XCTAssertEqual(threads, [false])
    }

    func testValueWithoutPrefetchComputesOnceInPlace() throws {
        let document = try document()
        var runs = 0
        let table = LoomDocumentValue(document: { document }, handler: "load", value: "table") { value -> [Int] in
            runs += 1
            return self.widths(value)
        }
        XCTAssertEqual(table.value.count, 8)
        table.prefetch()
        XCTAssertEqual(table.value.first, 16)
        XCTAssertEqual(runs, 1)
    }

    func testReadersDuringAPrefetchWaitForItsResult() throws {
        let document = try document()
        let started = DispatchSemaphore(value: 0)
        let release = DispatchSemaphore(value: 0)
        var runs = 0
        let table = LoomDocumentValue(document: { () -> Document? in
            started.signal()
            release.wait()
            return document
        }, handler: "load", value: "table") { value -> [Int] in
            runs += 1
            return self.widths(value)
        }
        table.prefetch()
        started.wait()
        var read: [[Int]] = []
        let lock = NSLock()
        let group = DispatchGroup()
        for _ in 0 ..< 4 {
            DispatchQueue.global().async(group: group) {
                let value = table.value
                lock.lock()
                read.append(value)
                lock.unlock()
            }
        }
        XCTAssertFalse(table.isReady)
        release.signal()
        XCTAssertEqual(group.wait(timeout: .now() + 5), .success)
        XCTAssertEqual(read.count, 4)
        XCTAssertTrue(read.allSatisfy { $0 == [16, 17, 18, 19, 20, 21, 22, 23] })
        XCTAssertEqual(runs, 1)
    }

    func testValueStillQueuedCanBeReadByAnotherPrefetch() {
        let queued = DispatchSemaphore(value: 0)
        let second = LoomDocumentValue(document: { nil }, handler: "load", value: "table") { _ in 2 }
        let first = LoomDocumentValue(document: { nil }, handler: "load", value: "table") { _ -> Int in
            queued.wait()
            return second.value + 1
        }
        first.prefetch()
        second.prefetch()
        queued.signal()
        let deadline = Date().addingTimeInterval(5)
        while !first.isReady, Date() < deadline {
            Thread.sleep(forTimeInterval: 0.001)
        }
        XCTAssertTrue(first.isReady)
        if first.isReady { XCTAssertEqual(first.value, 3) }
    }

    func testAMissingDocumentGivesTheTransformNil() {
        let table = LoomDocumentValue(document: { nil }, handler: "load", value: "table") { value -> Int in
            value == nil ? 0 : 1
        }
        XCTAssertEqual(table.value, 0)
    }
}

extension DocumentValueTests {
    func testEvaluatorsReplaceThePreviousDocumentAndItsMemoOnReload() throws {
        func evaluator(_ delta: Int, capacity: Int) throws -> LoomDocumentEvaluator {
            let source = """
            state count = 0
            state result = 0
            on measure(x) {
                count = count + 1
                result = x + \(delta)
            }
            Spacer()
            """
            let document = try Document(data: LoomCompiler.compile(source).encoded())
            return LoomDocumentEvaluator(id: "reload", document: document, memoizePureResults: capacity)
        }
        let first = try evaluator(1, capacity: 2)
        XCTAssertEqual(first.value("measure", [.int(20)], slot: "result"), .int(21))
        XCTAssertEqual(first.value("measure", [.int(20)], slot: "result"), .int(21))
        XCTAssertEqual(first.value("measure", [.int(20)], slot: "count"), .int(2))
        XCTAssertEqual(first.value("measure", [.int(21)], slot: "count"), .int(3))
        XCTAssertEqual(first.value("measure", [.int(20)], slot: "count"), .int(4))
        XCTAssertNil(first.value("missing", [], slot: "result"))
        let second = try evaluator(2, capacity: 0)
        XCTAssertEqual(second.value("measure", [.int(20)], slot: "result"), .int(22))
        XCTAssertEqual(second.value("measure", [.int(20)], slot: "count"), .int(2))
        XCTAssertEqual(second.value("measure", [.int(20)], slot: "count"), .int(3))
        XCTAssertEqual(first.value("measure", [.int(20)], slot: "result"), .int(21))
    }
}
