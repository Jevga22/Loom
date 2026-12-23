import AppKit
import XCTest
@testable import LoomCompiler
@testable import LoomCore
@testable import LoomUI

final class AccessibilityAdjustableTests: XCTestCase {
    var windows: [NSWindow] = []

    override func tearDown() {
        windows.forEach { $0.contentView = nil; $0.close() }
        windows = []
    }

    private func makeView(_ modifiers: String, extra: String = "") throws -> LoomView {
        let doc = try Document(data: LoomCompiler.compile("""
        state size = 0.5
        state off = false
        state increment = 7
        ZStack(alignment: .topLeading) {
            Rect().frame(width: 30, height: 240).margin(leading: 14, top: 20)
                .onDrag { if !ended { size = 0 } }
                .accessibility("Brush size", value: "\\(round(size * 100))%")
                \(modifiers)
                .id("size-slider")
            \(extra)
        }
        """).encoded())
        let view = LoomView(document: doc, frame: NSRect(x: 0, y: 0, width: 400, height: 300))
        let window = NSWindow(contentRect: view.frame, styleMask: [.borderless], backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        window.contentView = view
        windows.append(window)
        view.updateNow()
        return view
    }

    private let adjustable = ".accessibilityAdjustable(increment: { size = min(1, size + 0.1) }, decrement: { size = max(0, size - 0.1) })"

    private func element(_ view: LoomView, _ label: String) throws -> LoomAccessibilityElement {
        let elements = (view.accessibilityChildren() ?? []).compactMap { $0 as? LoomAccessibilityElement }
        return try XCTUnwrap(elements.first { $0.accessibilityLabel() == label })
    }

    private func size(_ view: LoomView) -> Double {
        view.runtime.value(of: "size")?.asDouble ?? -1
    }

    func testIncrementAndDecrementRunTheBlocksAndUpdateTheValue() throws {
        let view = try makeView(adjustable)
        let ax = try element(view, "Brush size")
        XCTAssertTrue(ax.isAccessibilitySelectorAllowed(#selector(NSAccessibilityElement.accessibilityPerformIncrement)))
        XCTAssertTrue(ax.isAccessibilitySelectorAllowed(#selector(NSAccessibilityElement.accessibilityPerformDecrement)))
        XCTAssertEqual(ax.accessibilityValue() as? String, "50%")
        XCTAssertTrue(ax.accessibilityPerformIncrement())
        XCTAssertEqual(size(view), 0.6, accuracy: 1e-9)
        XCTAssertEqual(ax.accessibilityValue() as? String, "60%")
        XCTAssertTrue(ax.accessibilityPerformDecrement())
        XCTAssertTrue(ax.accessibilityPerformDecrement())
        XCTAssertEqual(size(view), 0.4, accuracy: 1e-9)
        XCTAssertEqual(ax.accessibilityValue() as? String, "40%")
        XCTAssertEqual(view.runtime.value(of: "increment")?.asInt, 7, "the blocks do not shadow a state named increment")
    }

    func testWithoutTheModifierACustomSliderHasNoIncrement() throws {
        let view = try makeView(".accessibility(\"Brush size\", role: \"slider\")")
        let ax = try element(view, "Brush size")
        XCTAssertEqual(ax.accessibilityRole(), .slider)
        XCTAssertFalse(ax.isAccessibilitySelectorAllowed(#selector(NSAccessibilityElement.accessibilityPerformIncrement)))
        XCTAssertFalse(ax.accessibilityPerformIncrement())
        XCTAssertEqual(size(view), 0.5)
    }

    func testTheDefaultRoleIsSliderAndAnExplicitRoleWins() throws {
        XCTAssertEqual(try element(makeView(adjustable), "Brush size").accessibilityRole(), .slider)
        let explicit = try makeView(".accessibility(\"Brush size\", role: \"levelIndicator\")" + adjustable)
        let ax = try element(explicit, "Brush size")
        XCTAssertEqual(ax.accessibilityRole(), .levelIndicator)
        XCTAssertTrue(ax.accessibilityPerformIncrement())
        XCTAssertEqual(size(explicit), 0.6, accuracy: 1e-9)
        let tappable = try makeView(".onTap { off = !off }" + adjustable)
        XCTAssertEqual(try element(tappable, "Brush size").accessibilityRole(), .button)
        XCTAssertTrue(try element(tappable, "Brush size").accessibilityPerformIncrement())
        XCTAssertEqual(size(tappable), 0.6, accuracy: 1e-9)
    }

    func testADisabledViewRefusesAdjustment() throws {
        let view = try makeView(adjustable + ".disabled(!off)")
        let ax = try element(view, "Brush size")
        XCTAssertFalse(ax.isAccessibilitySelectorAllowed(#selector(NSAccessibilityElement.accessibilityPerformIncrement)))
        XCTAssertFalse(ax.accessibilityPerformIncrement())
        XCTAssertEqual(size(view), 0.5)
    }

    func testTheModifierAddsNoTabStop() throws {
        let view = try makeView(adjustable)
        XCTAssertTrue(view.focusables().isEmpty)
    }

    func testTheBuiltInSliderStillSteps() throws {
        let view = try makeView("", extra: "Slider(size).frame(width: 100, height: 20).margin(leading: 200, top: 20).onChange { size = newValue }.accessibility(\"Native\")")
        let ax = try element(view, "Native")
        XCTAssertTrue(ax.isAccessibilitySelectorAllowed(#selector(NSAccessibilityElement.accessibilityPerformIncrement)))
        XCTAssertTrue(ax.accessibilityPerformIncrement())
        XCTAssertEqual(size(view), 0.55, accuracy: 1e-9)
    }

    func testTheCompilerNeedsBothLabelledBlocks() {
        for bad in [
            ".accessibilityAdjustable(increment: { size += 0.1 })",
            ".accessibilityAdjustable { size += 0.1 }",
            ".accessibilityAdjustable(increment: { size += 0.1 }, decrement: { size -= 0.1 }, decrement: { size = 0 })",
            ".accessibilityAdjustable(increment: 1, decrement: { size -= 0.1 })",
        ] {
            XCTAssertThrowsError(try LoomCompiler.compile("state size = 0.5\nRect()\(bad)"), bad)
        }
    }

    func testDisabledSliderOffersNoIncrementOrDecrement() throws {
        let view = try makeView("", extra: """
        Slider(value: $size).frame(width: 200).margin(leading: 80, top: 20).accessibility("Volume").disabled(true)
        """)
        let ax = try element(view, "Volume")
        XCTAssertFalse(ax.isAccessibilitySelectorAllowed(#selector(NSAccessibilityElement.accessibilityPerformIncrement)))
        XCTAssertFalse(ax.isAccessibilitySelectorAllowed(#selector(NSAccessibilityElement.accessibilityPerformDecrement)))
    }

    func testAnAdjustableTextImageOrProgressReadsAsASlider() throws {
        let view = try makeView("", extra: """
        Text("Speed").accessibility("Speed", value: "\\(round(size * 100))%")\(adjustable)
        Image("dial").frame(width: 30, height: 30)\(adjustable)
        Progress(size).accessibilityLabel("Seek")\(adjustable)
        """)
        let sliders = (view.accessibilityChildren() ?? []).compactMap { $0 as? LoomAccessibilityElement }.filter { $0.accessibilityRole() == .slider }
        XCTAssertEqual(sliders.map { $0.accessibilityLabel() }, ["Speed", "", "Seek"])
        XCTAssertTrue(sliders.allSatisfy { $0.accessibilityPerformIncrement() })
        XCTAssertEqual(size(view), 0.8, accuracy: 1e-9)
    }

    func testABuiltInSliderAnswersItsNewValueAfterEveryStep() throws {
        let view = try makeView("", extra: "Slider(size, step: 0.1).frame(width: 100, height: 20).margin(leading: 200, top: 20).onChange { size = newValue }.accessibility(\"Native\")")
        let ax = try element(view, "Native")
        XCTAssertTrue(ax.accessibilityPerformIncrement())
        XCTAssertEqual(ax.accessibilityValue() as? Double ?? -1, 0.6, accuracy: 1e-9)
        XCTAssertTrue(ax.accessibilityPerformIncrement())
        XCTAssertEqual(ax.accessibilityValue() as? Double ?? -1, 0.7, accuracy: 1e-9)
        XCTAssertEqual(ax.accessibilityCustomActions()?.last?.handler?(), true)
        XCTAssertEqual(ax.accessibilityValue() as? Double ?? -1, 0.6, accuracy: 1e-9)
    }
}
