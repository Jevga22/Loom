import Foundation
import XCTest
@testable import LoomUI

final class OverrideSigningTests: XCTestCase {
    func testSignVerifyAndTamperDetection() {
        let key = Data(repeating: 0x42, count: LoomOverrideSigner.keyLength)
        let signer = LoomOverrideSigner { key }
        let payload = Data("screen content".utf8)
        guard let sig = signer.signature(fileName: "home.loom", data: payload) else {
            return XCTFail("expected signature")
        }
        let sidecar = LoomOverrideSigner.encode(sig)
        XCTAssertEqual(LoomOverrideSigner.decode(sidecar), sig)
        XCTAssertEqual(signer.verify(fileName: "home.loom", data: payload, sidecar: sidecar), .signed)
        XCTAssertEqual(signer.verify(fileName: "other.loom", data: payload, sidecar: sidecar), .mismatch)
        XCTAssertEqual(signer.verify(fileName: "home.loom", data: Data("tampered".utf8), sidecar: sidecar), .mismatch)
        XCTAssertEqual(signer.verify(fileName: "home.loom", data: payload, sidecar: Data("bad".utf8)), .mismatch)
    }

    func testShortOrMissingKeyReportsNoKey() {
        let missing = LoomOverrideSigner { nil }
        let short = LoomOverrideSigner { Data(repeating: 1, count: LoomOverrideSigner.keyLength - 1) }
        let validSidecar = LoomOverrideSigner.encode(Data(repeating: 0xab, count: LoomOverrideSigner.keyLength))
        XCTAssertNil(missing.signature(fileName: "a.loom", data: Data()))
        XCTAssertNil(short.signature(fileName: "a.loom", data: Data()))
        XCTAssertEqual(missing.verify(fileName: "a.loom", data: Data(), sidecar: validSidecar), .noKey)
        XCTAssertEqual(short.verify(fileName: "a.loom", data: Data(), sidecar: validSidecar), .noKey)
    }

    func testConstantTimeEqual() {
        XCTAssertTrue(LoomOverrideSigner.equal(Data([1, 2, 3]), Data([1, 2, 3])))
        XCTAssertFalse(LoomOverrideSigner.equal(Data([1, 2, 3]), Data([1, 2, 4])))
        XCTAssertFalse(LoomOverrideSigner.equal(Data([1, 2]), Data([1, 2, 3])))
    }
}
