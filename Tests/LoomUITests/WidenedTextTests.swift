import AppKit
import XCTest
@testable import LoomCompiler
@testable import LoomCore
@testable import LoomUI

final class WidenedTextTests: XCTestCase {
    private let bounds = NSRect(x: 0, y: 0, width: 300, height: 200)

    private func screen(_ text: String, size: Int, modifier: String, width: Double) throws -> LoomView {
        let document = try LoomCompiler.compile("""
        state panel = 200
        VStack { VStack { Text("\(text)").font(size: \(size))\(modifier) }.frame(width: panel) }
        """)
        let view = LoomView(document: document, initialState: ["panel": .double(width)], frame: bounds)
        view.updateNow()
        return view
    }

    private func textFrame(_ view: LoomView) -> CGRect {
        var frame = CGRect.null
        view.runtime.root.forEachDescendant { if $0.kind == .text { frame = $0.frame } }
        return frame
    }

    func testTextWiderThanItsPanelTakesItsOwnWidthOnceThePanelOpens() throws {
        for (text, size) in [("3", 13), ("😀", 40), ("A", 24), ("2 3", 13), ("Settings", 13)] {
            for modifier in ["", ".lineLimit(1)", ".align(.center)"] {
                let opened = textFrame(try screen(text, size: size, modifier: modifier, width: 200))
                XCTAssertGreaterThan(opened.width, 5)
                for width in [0.0, 1, 5] {
                    let view = try screen(text, size: size, modifier: modifier, width: width)
                    view.runtime.set("panel", .double(200))
                    view.updateNow()
                    XCTAssertEqual(textFrame(view), opened, "\(text)\(modifier) opened from \(width)")
                }
            }
        }
    }
}
