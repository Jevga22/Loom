import Foundation
import LoomAssetCore
import XCTest

final class ArchiveInflateTests: XCTestCase {
    private let text = Data((0..<40).map { "Loom asset line \($0): the quick brown fox jumps over the lazy dog.\n" }.joined().utf8)
    private let deflated = Data(base64Encoded: "pdW7DcJQDEbhnik8AcI27xmyRIALBJKY5Ca8pkeipEOntk736XcR0UiZcxqkrtoks60M5yTdWO2vsuvj0coxnnIZm1uWuKf+e67L90sOcZpOip9eYW+wd9jPYb+A/RL2K9ivYb+hfjBAKlApQaUGlSJUqlApQ6UOlUJUKtGoRMNbSCUalWhUolGJRiUalWhUolGJTiU6lej4LVOJTiU6lehUolOJTiX6vxI/")!

    func testStoredAndDeflatedEntries() throws {
        XCTAssertEqual(try extract(text, method: 0, contents: text), text)
        XCTAssertEqual(try extract(deflated, contents: text), text)
        XCTAssertEqual(try extract(storedBlocks(text), contents: text), text)
    }

    func testBytesAfterTheStreamAreRefused() {
        let adler = bigEndian(adler32(text))
        for tail in [Data([0]), Data([3, 0]), adler, adler + Data([0])] {
            XCTAssertThrowsError(try extract(deflated + tail, contents: text))
        }
    }

    func testTruncatedStreamsAreRefused() {
        for length in 0..<deflated.count {
            XCTAssertThrowsError(try extract(deflated.prefix(length), contents: text), "length \(length)")
        }
        XCTAssertThrowsError(try extract(storedBlocks(text, final: false), contents: text))
        XCTAssertThrowsError(try extract(storedBlocks(text, final: false) + bigEndian(adler32(text)), contents: text))
    }

    func testDeclaredSizeMustMatchTheStream() {
        for size in [0, 1, text.count - 1, text.count + 1] {
            let declared = Data((text + Data([0])).prefix(size))
            XCTAssertThrowsError(try extract(deflated, contents: declared), "size \(size)")
        }
    }

    func testEmptyOutput() throws {
        for stream in [Data([3, 0]), storedBlocks(Data())] {
            XCTAssertEqual(try extract(stream, contents: Data()), Data())
            XCTAssertThrowsError(try extract(stream + Data([0]), contents: Data()))
            XCTAssertThrowsError(try extract(stream.dropLast(), contents: Data()))
        }
        XCTAssertThrowsError(try extract(Data(), contents: Data()))
    }

    func testIncompressibleData() throws {
        var seed: UInt64 = 0x9e37_79b9_7f4a_7c15
        let noise = Data((0..<200_000).map { _ in
            seed ^= seed << 13
            seed ^= seed >> 7
            seed ^= seed << 17
            return UInt8(truncatingIfNeeded: seed >> 24)
        })
        XCTAssertEqual(try extract(storedBlocks(noise), contents: noise), noise)
        XCTAssertThrowsError(try extract(storedBlocks(noise).dropLast(), contents: noise))
    }

    private func extract(_ stream: Data, method: UInt16 = 8, contents: Data) throws -> Data? {
        let name = Data("assets/a".utf8)
        let shared = littleEndian(method) + littleEndian(UInt32(0)) + littleEndian(crc32(contents))
            + littleEndian(UInt32(stream.count)) + littleEndian(UInt32(contents.count)) + littleEndian(UInt16(name.count))
        var archive = Data([80, 75, 3, 4, 20, 0, 0, 0]) + shared + Data(count: 2) + name + stream
        let directory = archive.count
        archive += Data([80, 75, 1, 2, 20, 0, 20, 0, 0, 0]) + shared + Data(count: 16) + name
        let length = archive.count - directory
        archive += Data([80, 75, 5, 6, 0, 0, 0, 0, 1, 0, 1, 0])
        archive += littleEndian(UInt32(length)) + littleEndian(UInt32(directory)) + Data(count: 2)
        return try LoomAssetArchiveParser.files(archive)["assets/a"]
    }

    private func storedBlocks(_ data: Data, final: Bool = true) -> Data {
        var stream = Data()
        var start = 0
        repeat {
            let count = min(data.count - start, 65_535)
            stream.append(final && start + count == data.count ? 1 : 0)
            stream += littleEndian(UInt16(count)) + littleEndian(~UInt16(count))
            stream += data.dropFirst(start).prefix(count)
            start += count
        } while start < data.count
        return stream
    }

    private func littleEndian<Value: FixedWidthInteger>(_ value: Value) -> Data {
        Data((0..<(Value.bitWidth / 8)).map { UInt8(truncatingIfNeeded: value >> ($0 * 8)) })
    }

    private func bigEndian(_ value: UInt32) -> Data {
        Data(littleEndian(value).reversed())
    }

    private func crc32(_ data: Data) -> UInt32 {
        ~data.reduce(~UInt32(0)) { sum, byte in
            (0..<8).reduce(sum ^ UInt32(byte)) { (value: UInt32, _) -> UInt32 in
                value & 1 == 0 ? value >> 1 : value >> 1 ^ 0xedb8_8320
            }
        }
    }

    private func adler32(_ data: Data) -> UInt32 {
        let sums = data.reduce((low: UInt32(1), high: UInt32(0))) { sums, byte in
            let low = (sums.low + UInt32(byte)) % 65_521
            return (low, (sums.high + low) % 65_521)
        }
        return sums.high << 16 | sums.low
    }
}
