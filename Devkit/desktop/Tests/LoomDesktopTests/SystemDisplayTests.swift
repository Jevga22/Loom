@testable import LoomDesktop
import LoomCompiler
import LoomCore
import XCTest

final class SystemDisplayTests: XCTestCase {
    private var changed: (() -> Void)?
    private var reduces = false

    override func setUp() {
        GlassSetting.requested = .gpui
        GlassSetting.supported = { true }
        SystemDisplay.follow(reduceTransparency: { [unowned self] in reduces }) { [unowned self] action in
            changed = action
            return { [weak self] in self?.changed = nil }
        }
    }

    override func tearDown() {
        SystemDisplay.follow(reduceTransparency: { false }) { _ in {} }
        GlassSetting.requested = nil
        LoomStandardLibrary.reduceMotionOverride = nil
    }

    private func change(_ value: Bool) {
        reduces = value
        changed?()
    }

    private func screen(_ source: String, state: [String: Value] = [:]) throws -> Screen {
        let screen = try Screen(document: LoomCompiler.compile(source), title: "", size: CGSize(width: 100, height: 60), state: state)
        screen.painter.glass.send = { _ in true }
        screen.frame(CGSize(width: 100, height: 60), scale: 1, time: 0)
        return screen
    }

    private func text(_ screen: Screen) -> String? {
        var found: String?
        screen.runtime.root.forEachDescendant { if $0.kind == .text { found = $0.style.text } }
        return found
    }

    func testGlassIsAFlatPanelWhileTheSystemReducesTransparency() throws {
        let screen = try screen("ZStack {}.frame(width: 60, height: 40).glass(radius: 10)")
        XCTAssertEqual(screen.painter.flatPanels, 0)
        change(true)
        XCTAssertEqual(GlassSetting.summary, "glass: flat, the system reduces transparency")
        screen.frame(CGSize(width: 100, height: 60), scale: 1, time: 1)
        XCTAssertEqual(screen.painter.flatPanels, 1)
        change(false)
        screen.frame(CGSize(width: 100, height: 60), scale: 1, time: 2)
        XCTAssertEqual(screen.painter.flatPanels, 0)
    }

    func testAnOpenScreenFollowsBothSettings() throws {
        let screen = try screen("VStack { Text((env.reduceMotion ? \"still\" : \"moving\") + (env.reduceTransparency ? \" opaque\" : \" clear\")) }")
        XCTAssertEqual(text(screen), "moving clear")
        LoomStandardLibrary.reduceMotionOverride = true
        change(true)
        screen.frame(CGSize(width: 100, height: 60), scale: 1, time: 1)
        XCTAssertEqual(text(screen), "still opaque")
        XCTAssertTrue(screen.reducesMotion)
    }

    func testAValueFromTheMockFileStays() throws {
        let screen = try screen("Text(env.reduceMotion ? \"still\" : \"moving\")", state: ["env.reduceMotion": .bool(true)])
        change(true)
        XCTAssertEqual(screen.runtime.value(of: "env.reduceMotion"), .bool(true))
    }
}
