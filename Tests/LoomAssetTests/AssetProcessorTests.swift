import Foundation
import LoomAssetCore
import LoomAssetWire
import XCTest

final class AssetProcessorTests: XCTestCase {
    private typealias Operation = LoomAssetServiceInterface.Operation
    private typealias Status = LoomAssetServiceInterface.Status

    private struct Reply: Equatable {
        var status: Status
        var output: LoomAssetProcessor.Output?

        static let malformed = Reply(status: .malformed, output: nil)
    }

    private let manifest = ZipEntry("plugin.json", Data(#"{"format":1}"#.utf8))
    private let escapingPaths = [
        "../plugin.json", "documents/../../plugin.json", "/plugin.json", "./plugin.json", "documents//main.loom", "documents/",
        "..\\plugin.json", "documents\\main.loom", "C:/plugin.json", "documents/.hidden", "caf\u{e9}.json", "cafe\u{301}.json", "plugin.json\0"
    ]

    func testMinimalPluginAndWidgetStateRoundTrip() throws {
        let document = Data(#"Text("Hello")"#.utf8)
        let files = ["plugin.json": manifest.body, "documents/main.loom": document]
        let installed = try PropertyListSerialization.data(fromPropertyList: ["files": files], format: .binary, options: 0)
        XCTAssertEqual(reply(zip([manifest, ZipEntry("documents/main.loom", document)]), .archive), Reply(status: .success, output: .files(files)))
        XCTAssertEqual(reply(installed, .installedPackage), Reply(status: .success, output: .files(files)))
        XCTAssertEqual(try value(manifest.body, .pluginMetadata), .record(["format": .int(1)]))
        XCTAssertEqual(try value(Data(#"{"count":2,"open":true,"rows":["a",null]}"#.utf8), .widgetState),
                       .record(["count": .int(2), "open": .bool(true), "rows": .list([.string("a"), .null])]))
    }

    func testMalformedJSONIsRefusedForEveryJSONOperation() {
        let inputs = [Data(#"{"a":"#.utf8), Data(#"{"a":1}x"#.utf8), Data(#"{"a" 1}"#.utf8), Data(#"{"a":"b}"#.utf8), Data([0x7b, 0xff, 0x7d])]
        for operation in [Operation.json, .widgetState, .pluginMetadata, .widgetCallback] {
            for input in inputs {
                XCTAssertEqual(reply(input, operation), .malformed)
            }
        }
        let wide = Data((#"{"a":["# + Array(repeating: "0", count: 4096).joined(separator: ",") + "]}").utf8)
        XCTAssertEqual(reply(wide, .widgetState), .malformed)
        XCTAssertEqual(reply(wide, .json).status, .success)
        XCTAssertEqual(reply(Data(#"{"a":1,"a":2}"#.utf8), .pluginMetadata), .malformed)
    }

    func testDuplicateAndEscapingPathsAdmitNoPartialPackage() throws {
        for path in escapingPaths {
            XCTAssertEqual(reply(zip([manifest, ZipEntry(path, Data([1]))]), .archive), .malformed, path)
            let installed = try PropertyListSerialization.data(fromPropertyList: ["files": ["plugin.json": manifest.body, path: Data([1])]], format: .binary, options: 0)
            XCTAssertEqual(reply(installed, .installedPackage), .malformed, path)
        }
        XCTAssertEqual(reply(zip([manifest, manifest]), .archive), .malformed)
        XCTAssertEqual(reply(zip([manifest, ZipEntry("Plugin.json", Data([1]))]), .archive), .malformed)
        var link = ZipEntry("assets/link", Data("../../outside".utf8))
        XCTAssertEqual(reply(zip([manifest, link]), .archive).status, .success)
        link.mode = 0xa1ff
        XCTAssertEqual(reply(zip([manifest, link]), .archive), .malformed)
    }

    func testExcessExpansionAndCorruptEntriesAdmitNoPartialPackage() {
        let large = ZipEntry.zeros("assets/a.bin", repeats: 36_577)
        XCTAssertEqual(reply(zip([manifest, large]), .archive).status, .success)
        var second = large
        second.name = "assets/b.bin"
        XCTAssertEqual(reply(zip([manifest, large, second]), .archive), .malformed)
        var understated = large
        understated.size = 1024
        XCTAssertEqual(reply(zip([manifest, understated]), .archive), .malformed)
        XCTAssertEqual(reply(zip([manifest, ZipEntry("documents/main.loom", Data(count: (128 << 10) + 1))]), .archive), .malformed)
        XCTAssertEqual(reply(zip((0..<129).map { ZipEntry("assets/\($0)", Data()) }), .archive), .malformed)

        var corrupt = ZipEntry("assets/c.bin", Data([1, 2, 3]))
        corrupt.checksum ^= 1
        let processor = LoomAssetProcessor { XCTFail("The watchdog fired") }
        XCTAssertEqual(reply(zip([manifest, corrupt]), .archive, processor), .malformed)
        XCTAssertEqual(reply(zip([manifest]), .archive, processor), Reply(status: .success, output: .files(["plugin.json": manifest.body])))
    }

    func testInputLimitsAreCheckedBeforeWorkIsQueued() {
        let processor = LoomAssetProcessor { XCTFail("The watchdog fired") }
        func immediate(_ input: Data, _ operation: Int32) -> Status? {
            var result: Status?
            processor.prepare(input, operation: operation) { status, _ in result = status }
            return result
        }
        for operation in (1...9).compactMap(Operation.init(rawValue:)) {
            XCTAssertEqual(immediate(Data(), operation.rawValue), .malformed)
            XCTAssertEqual(immediate(Data(count: operation.maxInputBytes + 1), operation.rawValue), .malformed)
        }
        XCTAssertEqual(immediate(manifest.body, 0), .malformed)
        XCTAssertEqual(immediate(manifest.body, 10), .malformed)
    }

    func testPendingReplyBudgetRefusesTheFourthArchive() {
        let processor = LoomAssetProcessor { XCTFail("The watchdog fired") }
        let input = zip([manifest])
        let gate = DispatchSemaphore(value: 0)
        let finished = expectation(description: "The admitted archives finish")
        finished.expectedFulfillmentCount = 3
        for _ in 0..<3 {
            processor.prepare(input, operation: Operation.archive.rawValue) { status, _ in
                gate.wait()
                XCTAssertEqual(status, .success)
                finished.fulfill()
            }
        }
        var refused: Status?
        processor.prepare(input, operation: Operation.archive.rawValue) { status, _ in refused = status }
        XCTAssertEqual(refused, .busy)
        for _ in 0..<3 { gate.signal() }
        wait(for: [finished], timeout: 5)
    }

    private func reply(_ input: Data, _ operation: Operation,
                       _ processor: LoomAssetProcessor = LoomAssetProcessor { XCTFail("The watchdog fired") }) -> Reply {
        var result = Reply(status: .unavailable, output: nil)
        let finished = expectation(description: "The processor replies")
        processor.prepare(input, operation: operation.rawValue) { status, output in
            result = Reply(status: status, output: output)
            finished.fulfill()
        }
        wait(for: [finished], timeout: 10)
        return result
    }

    private func value(_ input: Data, _ operation: Operation) throws -> LoomAssetValue {
        guard case let .value(payload)? = reply(input, operation).output else { throw LoomAssetValuePayload.Failure.malformed }
        return try LoomAssetValuePayload.decode(payload, limits: XCTUnwrap(operation.valueLimits))
    }
}

func zip(_ entries: [ZipEntry]) -> Data {
    var bodies = Data()
    var directory = Data()
    for entry in entries {
        let name = Data(entry.name.utf8)
        let shared = fields([(entry.method, 2), (0, 4), (entry.checksum, 4), (entry.body.count, 4), (entry.size, 4), (name.count, 2)])
        directory.append(fields([(0x02014b50, 4), (20, 2), (20, 2), (0, 2)]))
        directory.append(shared)
        directory.append(fields([(0, 8), (entry.mode << 16, 4), (bodies.count, 4)]))
        directory.append(name)
        bodies.append(fields([(0x04034b50, 4), (20, 2), (0, 2)]))
        bodies.append(shared)
        bodies.append(fields([(0, 2)]))
        bodies.append(name)
        bodies.append(entry.body)
    }
    let end = fields([(0x06054b50, 4), (0, 4), (entries.count, 2), (entries.count, 2), (directory.count, 4), (bodies.count, 4), (0, 2)])
    return bodies + directory + end
}

private func fields(_ values: [(value: Int, bytes: Int)]) -> Data {
    var data = Data()
    for field in values {
        for index in 0..<field.bytes { data.append(UInt8(truncatingIfNeeded: field.value >> (index * 8))) }
    }
    return data
}

struct ZipEntry {
    var name: String
    var body: Data
    var method = 0
    var size: Int
    var checksum: Int
    var mode = 0x81a4

    init(_ name: String, _ body: Data) {
        self.name = name
        self.body = body
        size = body.count
        checksum = Self.checksum([UInt8](body))
    }

    static func zeros(_ name: String, repeats: Int) -> ZipEntry {
        var packed: [UInt8] = []
        var pending = 0
        var width = 0
        func write(_ bits: String) {
            for bit in bits.utf8 {
                pending |= Int(bit - 48) << width
                width += 1
                if width == 8 {
                    packed.append(UInt8(pending))
                    pending = 0
                    width = 0
                }
            }
        }
        let finalFixedBlock = "110", zeroLiteral = "00110000", repeat258 = "1100010100000", endOfBlock = "0000000"
        write(finalFixedBlock + zeroLiteral)
        for _ in 0..<repeats { write(repeat258) }
        write(endOfBlock + "0000000")
        var entry = ZipEntry(name, Data(packed))
        entry.method = 8
        entry.size = 1 + repeats * 258
        entry.checksum = checksum([UInt8](repeating: 0, count: entry.size))
        return entry
    }

    private static func checksum(_ bytes: [UInt8]) -> Int {
        var crc: UInt32 = 0xffff_ffff
        for byte in bytes { crc = table[Int(UInt8(truncatingIfNeeded: crc) ^ byte)] ^ (crc >> 8) }
        return Int(~crc)
    }

    private static let table = (0..<256).map { index -> UInt32 in
        (0..<8).reduce(UInt32(index)) { crc, _ in crc & 1 == 1 ? 0xedb8_8320 ^ (crc >> 1) : crc >> 1 }
    }
}
