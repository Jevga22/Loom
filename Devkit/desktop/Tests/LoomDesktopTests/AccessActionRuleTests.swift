@testable import LoomDesktop
@testable import LoomRenderer
import LoomCompiler
import LoomCore
import XCTest

final class AccessActionRuleTests: ScreenTestCase {
    override var size: CGSize { CGSize(width: 300, height: 200) }

    func testATrustedAccessibilityPressActionIsOfferedAndPerformed() throws {
        let source = """
        state taps = 0
        VStack { Rect().frame(width: 80, height: 40).accessibilityLabel("Action").onAccessibilityPress { taps += 1 } }
        """
        let screen = try open(source)
        let action = try node(screen, "Action")
        XCTAssertTrue(action.allowed.contains(.press))
        XCTAssertEqual(action.role, .button)
        screen.perform(action, .press, value: .nan, text: "")
        XCTAssertEqual(screen.runtime.value(of: "taps")?.asInt, 1)
        let untrusted = try open(source, trust: .user)
        let guarded = try node(untrusted, "Action")
        XCTAssertFalse(guarded.allowed.contains(.press))
        XCTAssertNotEqual(guarded.role, .button)
    }

    private func assertUntrustedPressRunsOnTap(_ source: String) throws {
        let untrusted = try open(source, trust: .user)
        let fallback = try node(untrusted, "Both")
        XCTAssertTrue(fallback.allowed.contains(.press))
        untrusted.perform(fallback, .press, value: .nan, text: "")
        XCTAssertEqual(untrusted.runtime.value(of: "taps")?.asInt, 1)
        XCTAssertEqual(untrusted.runtime.value(of: "presses")?.asInt, 0)
    }

    func testAnUntrustedPressActionFallsBackToOnTap() throws {
        let source = """
        state taps = 0
        state presses = 0
        VStack { Rect().frame(width: 80, height: 40).accessibilityLabel("Both").onTap { taps += 1 }.onAccessibilityPress { presses += 1 } }
        """
        let trusted = try open(source)
        let allowed = try node(trusted, "Both")
        XCTAssertTrue(allowed.allowed.contains(.press))
        trusted.perform(allowed, .press, value: .nan, text: "")
        XCTAssertEqual(trusted.runtime.value(of: "taps")?.asInt, 0)
        XCTAssertEqual(trusted.runtime.value(of: "presses")?.asInt, 1)
        try assertUntrustedPressRunsOnTap(source)
    }

    func testAnInteractiveSliderOffersPressAdjustAndEdit() throws {
        let screen = try open("""
        state volume = 40
        state step = 1
        VStack(spacing: 0) {
            Slider(value: $volume, min: 0, max: 100, step: 10).frame(width: 200, height: 30).accessibilityLabel("Volume")
            StepSlider(value: step, steps: ["S", "M", "L"]).frame(width: 200, height: 30).onChange { step = newValue }.accessibilityLabel("Size")
            StepSlider(value: 1, steps: ["S", "M", "L"]).frame(width: 200, height: 30).accessibilityLabel("Fixed")
            Slider(value: $volume).frame(width: 200, height: 30).accessibilityLabel("Off").disabled(true)
        }
        """)
        XCTAssertTrue(try node(screen, "Volume").allowed.isSuperset(of: [.press, .adjust, .edit, .reveal]))
        XCTAssertTrue(try node(screen, "Size").allowed.isSuperset(of: [.press, .adjust, .edit, .reveal]))
        XCTAssertEqual(try node(screen, "Fixed").allowed, .reveal)
        XCTAssertEqual(try node(screen, "Off").allowed, .reveal)
    }

    func testAnAccessibilityAdjustableOffersAdjustOnlyWhenEnabled() throws {
        let screen = try open("""
        state on = false
        VStack(spacing: 0) {
            Rect().frame(width: 40, height: 40).accessibilityLabel("Adjust").accessibilityAdjustable(increment: { on = true }, decrement: { on = false })
            Rect().frame(width: 40, height: 40).accessibilityLabel("Locked").accessibilityAdjustable(increment: { on = true }, decrement: { on = false }).disabled(true)
        }
        """)
        XCTAssertTrue(try node(screen, "Adjust").allowed.contains(.adjust))
        XCTAssertFalse(try node(screen, "Adjust").allowed.contains(.press))
        XCTAssertEqual(try node(screen, "Locked").allowed, .reveal)
    }

    func testADisabledViewDoesNotRunAccessibilityPressOrFocusFields() throws {
        let source = """
        state taps = 0
        state presses = 0
        state query = ""
        VStack(spacing: 0) {
            Rect().frame(width: 80, height: 40).accessibilityLabel("Both").onTap { taps += 1 }.onAccessibilityPress { presses += 1 }.disabled(true)
            SearchField("Find", text: $query).frame(width: 120, height: 32).accessibilityLabel("Search").onTap { taps += 1 }.disabled(true)
        }
        """
        let trusted = try open(source)
        let both = try node(trusted, "Both")
        XCTAssertFalse(both.allowed.contains(.press))
        trusted.perform(both, .press, value: .nan, text: "")
        XCTAssertEqual(trusted.runtime.value(of: "presses")?.asInt, 0)
        XCTAssertEqual(trusted.runtime.value(of: "taps")?.asInt, 0)
        let search = try node(trusted, "Search")
        trusted.perform(search, .press, value: .nan, text: "")
        XCTAssertNil(trusted.painter.field)
        try assertUntrustedPressRunsOnTap(source)
    }
}
