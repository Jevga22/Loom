@testable import LoomDesktop
import LoomCompiler
import LoomCore
import XCTest

final class PressDimmingTests: XCTestCase {
    private let size = CGSize(width: 200, height: 100), point = CGPoint(x: 100, y: 50)

    private func open(_ source: String) throws -> Screen {
        let screen = try Screen(document: LoomCompiler.compile(source), title: "", size: size, state: [:])
        screen.emitted = { _, _ in true }
        screen.frame(size, scale: 1, time: 0)
        return screen
    }

    private func pressed(_ modifiers: String) throws -> Double {
        let screen = try open("ZStack { Image(\"face\").frame(width: 100, height: 40) }.fillWidth().fillHeight()\(modifiers).onTap {}")
        var alphas: [Double] = []
        screen.draw { _, canvas, _ in
            alphas.append(canvas.alpha)
            return true
        }
        screen.down(point, button: 0, clicks: 1, modifiers: 0)
        screen.frame(size, scale: 1, time: 0)
        screen.frame(size, scale: 1, time: 1)
        return try XCTUnwrap(alphas.last)
    }

    func testAPressDimsAViewWithoutItsOwnFeedback() throws {
        XCTAssertEqual(try pressed(""), 0.6, accuracy: 0.001)
        XCTAssertEqual(try pressed(".pressOpacity(0.3)"), 0.3, accuracy: 0.001)
    }

    func testAViewWithAStateColorDoesNotDim() throws {
        for modifiers in [".hoverColor(.highlight)", ".pressColor(.highlight)", ".hoverColor(.highlight).pressOpacity(0.3)", ".pressColor(\"#00000000\")", ".pressOpacity(1)"] {
            XCTAssertEqual(try pressed(modifiers), 1, modifiers)
        }
    }

    func testInteractiveGlassDimsOnlyWhereItCannotSwell() throws {
        let supported = GlassSetting.supported
        GlassSetting.supported = { true }
        defer { (GlassSetting.requested, GlassSetting.supported) = (nil, supported) }
        for (backend, alpha) in [(GlassBackend.gpui, 1.0), (.flat, 0.6)] {
            GlassSetting.requested = backend
            XCTAssertEqual(try pressed(".glass(radius: 12, interactive: true)"), alpha, accuracy: 0.001)
        }
    }

    func testControlsAndFieldsDoNotDim() throws {
        for control in ["Toggle(value: true).onTap {}", "Slider(value: $level)", "StepSlider(value: 1, steps: [\"S\", \"M\", \"L\"]).onChange {}", "Segments(titles: [\"A\", \"B\"], binding: $step)", "TextField(\"Name\", text: $name)"] {
            let screen = try open("state level = 0.5\nstate step = 0\nstate name = \"\"\nZStack { \(control).frame(width: 160, height: 40) }.fillWidth().fillHeight()")
            let e = try XCTUnwrap(screen.hit(point, Screen.interactive)?.element, control)
            XCTAssertFalse(PressScales.dims(e), control)
        }
    }

    func testChartsDoNotDim() throws {
        let screen = try open("""
        state days = [1704067200.0, 1704153600.0, 1704240000.0]
        state series = [["id": "y0", "name": "A", "values": [1.0, 5.0, 2.0]], ["id": "y1", "name": "B", "values": [2.0, 1.0, 3.0]]]
        state range = [0.0, 1.0]
        state visible = ["y0", "y1"]
        VStack(spacing: 0) {
            Chart(type: .line, series: series, x: days, range: $range, visible: $visible).fillWidth().frame(height: 40)
            ChartPreview(type: .line, series: series, x: days, range: $range, visible: $visible).fillWidth().frame(height: 20)
            ChartLegend(series: series, visible: $visible).fillWidth()
        }
        """)
        var kinds: Set<NodeKind> = []
        for y in stride(from: 1.0, to: 100, by: 2) {
            guard let e = screen.hit(CGPoint(x: 100, y: y), Screen.interactive)?.element else { continue }
            kinds.insert(e.kind)
            XCTAssertFalse(PressScales.dims(e), "\(e.kind)")
        }
        XCTAssertEqual(kinds, [.chart, .chartPreview, .chartLegend])
    }
}
