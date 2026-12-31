import Foundation
import LoomCompiler
import LoomCore
@_spi(LoomDesktop) @testable import LoomUI
import XCTest

final class SnapshotRequestTests: XCTestCase {
    private func element(_ id: String, in session: LoomLayoutSession) throws -> Element { try XCTUnwrap(session.runtime.root.style.id == id ? session.runtime.root : session.runtime.root.descendant(id: id)) }

    func testProtectedHiddenAndOwnContentIsNotCaptured() throws {
        let session = LoomLayoutSession(document: try LoomCompiler.compile("""
        VStack {
            Rect().frame(width: 10, height: 10).id("plain")
            VStack { Rect().frame(width: 10, height: 10).preventsCapture() }.id("holdsSecret")
            VStack { Rect().frame(width: 10, height: 10).id("inSecret") }.preventsCapture()
            VStack { Rect().frame(width: 10, height: 10).id("inHidden") }.hidden(true)
            VStack { Rect().frame(width: 10, height: 10).id("media") }.id("holdsMedia")
        }.id("root")
        """), measurer: ZeroTextMeasurer())
        _ = session.layout(in: CGSize(width: 200, height: 200))
        let media = try element("media", in: session)
        for (id, allowed) in [("plain", true), ("holdsSecret", false), ("inSecret", false), ("inHidden", false), ("media", false), ("holdsMedia", false)] {
            XCTAssertEqual(LoomElementTexture.permits(try element(id, in: session), for: media), allowed, id)
        }
    }
}
