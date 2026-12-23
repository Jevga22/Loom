import Foundation
@testable import LoomDesktop
import LoomCompiler
import LoomCore
import XCTest

final class GradientStopTests: XCTestCase {
    private func shot(_ gradient: String) throws -> Data {
        let source = "ZStack { Rect().\(gradient).frame(width: 80, height: 60).cornerRadius(12) }.fillWidth().fillHeight()"
        return try shot(source: source, scale: 2)
    }

    private func shot(source: String, scale: Int) throws -> Data {
        let screen = try Screen(document: LoomCompiler.compile(source), title: "", size: CGSize(width: 100, height: 100), state: [:])
        let file = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString + ".png")
        defer { try? FileManager.default.removeItem(at: file) }
        XCTAssertTrue(try Desktop.run(screen, Options(["gradient.loom", "--scale", String(scale), "--shot", file.path])))
        return try Data(contentsOf: file)
    }

    func testGradientKeyframesMatchStaticStopsAndColors() throws {
        let base = ##"gradient(colors: ["#ffffff", "#ffffff", "#ffffff"], angle: 90)"##
        let tracks = ##"keyframes(gradientColors: [["#ff0000", "#00ff00", "#0000ff"], ["#0000ff", "#00ff00", "#ff0000"]], gradientStops: [[0, 0, 1], [0, 0.5, 1]], duration: 1, curve: "linear")"##
        let animated = try shot(base + "." + tracks + ".scrub(by: 0.5)")
        let expected = try shot(##"gradient(colors: ["#800080", "#00ff00", "#800080"], stops: [0, 0.25, 1], angle: 90)"##)
        XCTAssertEqual(animated, expected)
        XCTAssertNotEqual(animated, try shot(base))
    }

    func testInvalidGradientCountsLeaveTheModelAlone() throws {
        let base = ##"gradient(colors: ["#ff0000", "#0000ff"], angle: 90)"##
        let tracks = ##"keyframes(gradientColors: [["#ffffff"], ["#000000", "#000000", "#ffffff"]], gradientStops: [[0], [1]], duration: 1)"##
        XCTAssertEqual(try shot(base + "." + tracks + ".scrub(by: 0.5)"), try shot(base))
    }

    func testADiagonalBandOfLightIsDrawn() throws {
        let nothing = try shot("fill(\"clear\")")
        XCTAssertNotEqual(try shot("gradient(colors: [\"#ff000000\", \"#ff0000\", \"#ff000000\"], start: [0, 0], end: [1, 1])"), nothing)
        XCTAssertEqual(try shot("gradient(colors: [\"#ff000000\", \"#ff000000\", \"#ff000000\"], start: [0, 0], end: [1, 1])"), nothing)
    }

    func testABandOfLightIsDrawnOnATurnedView() throws {
        for angle in [45, 90] {
            func band(_ middle: String) throws -> Data { try shot("gradient(colors: [\"#ff000000\", \"\(middle)\", \"#ff000000\"], angle: \(angle)).rotation(20)") }
            XCTAssertNotEqual(try band("#ff0000"), try band("#ff000000"))
        }
    }

    func testAFadingGradientKeepsItsMiddleColor() throws {
        let three = try shot("gradient(colors: [\"#ff0000\", \"#00ff00\", \"#0000ff\"], angle: 45).opacity(0.5)")
        XCTAssertNotEqual(three, try shot("gradient(colors: [\"#ff0000\", \"#0000ff\"], angle: 45).opacity(0.5)"))
    }

    #if !os(Android)
    func testLargeStartAngleKeepsItsDirection() throws {
        let palette = try Palette(file: nil, name: "Day")
        let angle = 1e18
        let value = Value.record(["type": .string("conic"), "startAngle": .double(angle),
                                  "colors": .list([.string("#ff0000"), .string("#0000ff")])])
        let gradient = try XCTUnwrap(Painter.gradient(value, .zero, palette))
        XCTAssertEqual(cos(gradient.angle), cos(angle), accuracy: 1e-12)
        XCTAssertEqual(sin(gradient.angle), sin(angle), accuracy: 1e-12)
    }

    func testFullTurnsKeepTheFirstColorOnTheStartingRay() throws {
        func turn(_ angle: Double) throws -> Data {
            let source = """
            Rect().frame(width: 100, height: 100)
                .gradient(type: "conic", colors: ["#ff0000", "#0000ff"], center: [0.5, 0.505], startAngle: \(angle))
            """
            return try shot(source: source, scale: 1)
        }
        let original = try turn(0)
        XCTAssertEqual(original, try turn(2 * .pi))
        XCTAssertEqual(original, try turn(-2 * .pi))
    }

    func testTurnedConicKeepsTheParentsRoundedClip() throws {
        func clipped(_ angle: Int) throws -> Data {
            let source = """
            ZStack {
                Rect().frame(width: 100, height: 100)
                    .gradient(type: "conic", colors: ["#ff0000", "#ff0000"]).rotation(\(angle))
            }.frame(width: 100, height: 100).cornerRadius(24).clip()
            """
            return try shot(source: source, scale: 1)
        }
        XCTAssertEqual(try clipped(0), try clipped(90))
    }

    func testConicRejectsNonFiniteCoordinatesAndPreservesTransparentStops() throws {
        let palette = try Palette(file: nil, name: "Day")
        for invalid in [Double.nan, .infinity, .greatestFiniteMagnitude] {
            let value = Value.record(["type": .string("conic"), "center": .list([.double(invalid), .int(0)]),
                                      "startAngle": .double(invalid), "colors": .list([.string("#ff000000"), .string("#0000ff")])])
            let gradient = try XCTUnwrap(Painter.gradient(value, .zero, palette))
            XCTAssertEqual(gradient.conic, CGPoint(x: 0.5, y: 0.5))
            XCTAssertTrue(gradient.angle.isFinite)
            XCTAssertEqual(gradient.stops.first?.ink.packed, 0xff000000)
        }
    }

    func testConicStartsAtTheGivenAngleAroundItsCenter() throws {
        let colors = "colors: [\"#ff0000\", \"#00ff00\", \"#0000ff\"], locations: [0, 0.25, 1]"
        let conic = "gradient(type: \"conic\", \(colors)"
        let original = try shot("\(conic))")
        XCTAssertNotEqual(original, try shot("gradient(\(colors))"))
        let turned = try shot("\(conic), startAngle: 1.5707963267948966)")
        XCTAssertNotEqual(original, turned)
        XCTAssertEqual(turned, try shot("\(conic), start: [0.5, 0.5], end: [0.5, 1])"))
        let shifted = try shot("\(conic), center: [0.25, 0.5])")
        XCTAssertNotEqual(original, shifted)
        XCTAssertEqual(shifted, try shot("\(conic), start: [0.25, 0.5], end: [0, 0], startAngle: 0)"))
    }
    #endif
}
