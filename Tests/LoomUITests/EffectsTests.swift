import AppKit
import XCTest
@testable import LoomCompiler
@testable import LoomCore
@testable import LoomUI

final class EffectsTests: XCTestCase {
    func render(_ source: String, images: [String: CGImage] = [:]) throws -> (LoomView, NSWindow) {
        let doc = try Document(data: LoomCompiler.compile(source).encoded())
        var theme = LoomTheme.light
        theme.images = { images[$0] }
        let view = LoomView(document: doc, theme: theme, frame: NSRect(x: 0, y: 0, width: 300, height: 300))
        let window = NSWindow(contentRect: view.frame, styleMask: [.titled], backing: .buffered, defer: false)
        window.contentView = view
        view.updateNow()
        return (view, window)
    }

    func element(_ view: LoomView, id: String) -> Element {
        var found: Element?
        view.runtime.root.forEachDescendant { if found == nil, $0.style.id == id { found = $0 } }
        return found!
    }

    func layer(_ view: LoomView, id: String) throws -> LoomLayer {
        try XCTUnwrap(element(view, id: id).renderObject as? LoomLayer)
    }

    func testLinearAndRadialGradients() throws {
        let (view, window) = try render("""
        VStack {
            Rect().frame(width: 100, height: 40).cornerRadius(8).gradient(colors: ["red", "blue"], angle: 0).id("linear")
            Rect().frame(width: 100, height: 40).gradient(colors: ["red", "green", "blue"], stops: [0, 0.2, 1], type: "radial").id("radial")
        }
        """)
        let linear = try XCTUnwrap(try layer(view, id: "linear").sublayers?.first as? LoomGradientLayer)
        XCTAssertEqual(linear.colors?.count, 2)
        XCTAssertEqual(linear.startPoint.x, 0, accuracy: 0.001)
        XCTAssertEqual(linear.startPoint.y, 0.5, accuracy: 0.001)
        XCTAssertEqual(linear.endPoint.x, 1, accuracy: 0.001)
        XCTAssertEqual(linear.cornerRadius, 8)
        XCTAssertEqual(linear.frame.size, CGSize(width: 100, height: 40))
        XCTAssertNil(try layer(view, id: "linear").backgroundColor)
        let radial = try XCTUnwrap(try layer(view, id: "radial").sublayers?.first as? LoomGradientLayer)
        XCTAssertEqual(radial.type, .radial)
        XCTAssertEqual(radial.locations?.map { $0.doubleValue }, [0, 0.2, 1])
        XCTAssertEqual(radial.startPoint, CGPoint(x: 0.5, y: 0.5))
        XCTAssertEqual(radial.endPoint, CGPoint(x: 1, y: 1))
        _ = window
    }

    func testRadialGradientTakesAnOffCentreStartAndEnd() throws {
        let (view, window) = try render("""
        VStack {
            Circle().frame(width: 60, height: 60).gradient(colors: ["red", "blue"], type: "radial", start: [0.46, 0.43], end: [0.98, 0.94]).id("glow")
        }
        """)
        let glow = try XCTUnwrap(try layer(view, id: "glow").sublayers?.first as? LoomGradientLayer)
        XCTAssertEqual(glow.type, .radial)
        XCTAssertEqual(glow.startPoint.x, 0.46, accuracy: 1e-9)
        XCTAssertEqual(glow.startPoint.y, 0.43, accuracy: 1e-9)
        XCTAssertEqual(glow.endPoint.x, 0.98, accuracy: 1e-9)
        XCTAssertEqual(glow.endPoint.y, 0.94, accuracy: 1e-9)
        _ = window
    }

    func testGradientStartEndPointsAndContinuousCorners() throws {
        let (view, window) = try render("""
        VStack {
            Rect().frame(width: 200, height: 40).gradient(colors: ["red", "green", "blue"], start: [0, 1], end: [1, 0]).cornerRadius(20, curve: "continuous").id("points")
            Rect().frame(width: 120, height: 32).gradient(colors: ["red", "blue"], angle: 0).cornerRadius(999, curve: "continuous").id("pill")
            Rect().frame(width: 100, height: 40).gradient(colors: ["red", "blue"], start: [0, 1]).id("half")
        }
        """)
        let points = try XCTUnwrap(try layer(view, id: "points").sublayers?.first as? LoomGradientLayer)
        XCTAssertEqual(points.startPoint, CGPoint(x: 0, y: 1))
        XCTAssertEqual(points.endPoint, CGPoint(x: 1, y: 0))
        XCTAssertEqual(points.cornerRadius, 20)
        XCTAssertTrue(points.masksToBounds)
        XCTAssertEqual(points.cornerCurve, .continuous)
        let pill = try XCTUnwrap(try layer(view, id: "pill").sublayers?.first as? LoomGradientLayer)
        XCTAssertEqual(pill.cornerRadius, 16)
        XCTAssertTrue(pill.masksToBounds)
        XCTAssertEqual(pill.cornerCurve, .continuous)
        let half = try XCTUnwrap(try layer(view, id: "half").sublayers?.first as? LoomGradientLayer)
        XCTAssertEqual(half.startPoint.y, 0, accuracy: 0.001)
        XCTAssertEqual(half.endPoint.y, 1, accuracy: 0.001)
        _ = window
    }

    func testShadowStyleAndPlainShadow() throws {
        let (view, window) = try render("""
        VStack {
            Rect().frame(width: 50, height: 50).fill("white").shadow(color: "red", radius: 10, x: 2, y: 4, opacity: 0.5).id("styled")
            Rect().frame(width: 50, height: 50).fill("white").shadow(4).id("plain")
        }
        """)
        let styled = try layer(view, id: "styled")
        XCTAssertEqual(styled.shadowRadius, 10)
        XCTAssertEqual(styled.shadowOffset, CGSize(width: 2, height: 4))
        XCTAssertEqual(styled.shadowOpacity, 0.5)
        XCTAssertEqual(styled.shadowColor, LoomTheme.light.colors["red"])
        let plain = try layer(view, id: "plain")
        XCTAssertEqual(plain.shadowRadius, 4)
        XCTAssertEqual(plain.shadowOpacity, 0.18)
        _ = window
    }

    func testBlurRotation3DAndMasks() throws {
        let image = CGContext(data: nil, width: 4, height: 4, bitsPerComponent: 8, bytesPerRow: 0, space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!.makeImage()!
        let (view, window) = try render("""
        VStack {
            Rect().frame(width: 40, height: 40).fill("red").blur(5).id("blur")
            Rect().frame(width: 40, height: 40).fill("red").offset(x: 3).rotation3D(30, axis: "y", perspective: 400).id("rot")
            Rect().frame(width: 60, height: 40).fill("red").mask("circle").id("circle")
            Rect().frame(width: 40, height: 40).fill("red").mask(image: "star").id("image")
        }
        """, images: ["star": image])
        XCTAssertTrue(view.layerUsesCoreImageFilters)
        XCTAssertEqual(try layer(view, id: "blur").filters?.count, 1)
        let t = try layer(view, id: "rot").transform
        XCTAssertEqual(t.m34, -1 / 400 * cos(30 * .pi / 180), accuracy: 0.0001)
        XCTAssertEqual(t.m41, 3, accuracy: 0.001)
        let circle = try XCTUnwrap(try layer(view, id: "circle").mask as? LoomPathLayer)
        XCTAssertEqual(circle.path?.boundingBox, CGRect(x: 10, y: 0, width: 40, height: 40))
        XCTAssertTrue(try layer(view, id: "image").mask?.contents as! CGImage === image)
        _ = window
    }

    func testPathScalesIntoItsFrame() throws {
        let (view, window) = try render("""
        VStack { Path("M0 0 L10 0 L5 8 Z").frame(width: 20, height: 40).fill("red").border("blue", 2).id("tri") }
        """)
        let l = try layer(view, id: "tri")
        let shape = try XCTUnwrap(l.sublayers?.first as? LoomPathLayer)
        let box = try XCTUnwrap(shape.path?.boundingBox)
        XCTAssertEqual(box.width, 20, accuracy: 0.001)
        XCTAssertEqual(box.height, 16, accuracy: 0.001)
        XCTAssertEqual(box.minY, 12, accuracy: 0.001)
        XCTAssertEqual(shape.fillColor, LoomTheme.light.colors["red"])
        XCTAssertEqual(shape.lineWidth, 2)
        XCTAssertNil(l.backgroundColor)
        XCTAssertEqual(l.borderWidth, 0)
        XCTAssertNotNil(LoomPathData.path("m1 1 h4 v4 c0 1 1 1 1 0 q1 1 2 0 z"))
        XCTAssertNil(LoomPathData.path("M0 0 X3"))
        _ = window
    }

    func testPathDataFollowsSVGForSmoothCurvesArcsAndClose() throws {
        func same(_ a: String, _ b: String, file: StaticString = #filePath, line: UInt = #line) throws {
            let x = try XCTUnwrap(LoomPathData.parsePath(a), a, file: file, line: line)
            let y = try XCTUnwrap(LoomPathData.parsePath(b), b, file: file, line: line)
            XCTAssertEqual(x, y, "\(a) vs \(b)", file: file, line: line)
        }
        try same("M0 0 C10 0 20 10 20 20 S30 40 40 40", "M0 0 C10 0 20 10 20 20 C20 30 30 40 40 40")
        try same("M0 0 C10 0 20 10 20 20 s10 20 20 20", "M0 0 C10 0 20 10 20 20 C20 30 30 40 40 40")
        try same("M0 0 L5 5 S10 10 20 20", "M0 0 L5 5 C5 5 10 10 20 20")
        try same("M0 0 Q10 10 20 0 T40 0 t20 0", "M0 0 Q10 10 20 0 Q30 -10 40 0 Q50 10 60 0")
        try same("M0 0 L10 0 T20 0", "M0 0 L10 0 Q10 0 20 0")
        try same("M10 10 L20 10 L20 20 Z l5 0", "M10 10 L20 10 L20 20 Z M10 10 L15 10")
        try same("M10 10 L20 10 L20 20 z m5 0 l1 1", "M10 10 L20 10 L20 20 Z M15 10 L16 11")
        try same("M.5.5L1e1-2", "M0.5 0.5 L10 -2")
        try same("m1 1 2 2 3 3", "M1 1 L3 3 L6 6")
        try same("M0 0a10 10 0 0120 0", "M0 0 a10 10 0 0 1 20 0")
        try same("M0 0 A0 10 0 0 1 20 0", "M0 0 L20 0")

        let half = try XCTUnwrap(LoomPathData.parsePath("M0 0 A10 10 0 0 1 20 0"))
        let box = half.boundingBoxOfPath
        XCTAssertEqual(box.minX, 0, accuracy: 0.01)
        XCTAssertEqual(box.maxX, 20, accuracy: 0.01)
        XCTAssertEqual(box.minY, -10, accuracy: 0.05)
        XCTAssertEqual(box.maxY, 0, accuracy: 0.01)
        XCTAssertEqual(half.currentPoint.x, 20, accuracy: 1e-9)
        let other = try XCTUnwrap(LoomPathData.parsePath("M0 0 A10 10 0 0 0 20 0")).boundingBoxOfPath
        XCTAssertEqual(other.maxY, 10, accuracy: 0.05)
        let scaled = try XCTUnwrap(LoomPathData.parsePath("M0 0 A1 1 0 0 1 20 0")).boundingBoxOfPath
        XCTAssertEqual(scaled.minY, -10, accuracy: 0.05)
        let large = try XCTUnwrap(LoomPathData.parsePath("M0 0 A20 20 0 1 1 20 0")).boundingBoxOfPath
        XCTAssertGreaterThan(large.height, 30)
        let rotated = try XCTUnwrap(LoomPathData.parsePath("M0 0 A20 10 90 0 1 0 40")).boundingBoxOfPath
        XCTAssertEqual(rotated.width, 10, accuracy: 0.05)
        XCTAssertEqual(rotated.height, 40, accuracy: 0.05)

        XCTAssertNil(LoomPathData.parsePath("L10 10"))
        XCTAssertNil(LoomPathData.parsePath("M0 0 Z 5"))
        XCTAssertNil(LoomPathData.parsePath("M0 0 A10 10 0 2 1 20 0"))
        XCTAssertNil(LoomPathData.parsePath("M0 0 L"))
        XCTAssertNil(LoomPathData.parsePath("5 5"))
    }

    func testPathViewsCompileAndDrawArcsAndSmoothCurves() throws {
        let document = try LoomCompiler.compile("""
        ZStack(alignment: .topLeading) {
            Path("M0 10 A10 10 0 0 1 20 10 S30 20 40 10 T60 10 Z").fill("#3366cc").frame(width: 60, height: 20)
        }.fillWidth().fillHeight()
        """)
        let ink = LoomContextInk(document: document)
        ink.prepare(state: [:], size: CGSize(width: 60, height: 20), theme: .light)
        let context = try XCTUnwrap(CGContext(data: nil, width: 60, height: 20, bitsPerComponent: 8, bytesPerRow: 240,
                                              space: try XCTUnwrap(CGColorSpace(name: CGColorSpace.sRGB)), bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue))
        XCTAssertTrue(ink.draw(in: context, dirtyRect: CGRect(x: 0, y: 0, width: 60, height: 20), flipped: false))
        let bytes = try XCTUnwrap(context.makeImage()?.dataProvider?.data) as Data
        XCTAssertGreaterThan(stride(from: 3, to: bytes.count, by: 4).filter { bytes[$0] > 0 }.count, 100)
    }

    func testEffectsRoundTripStayRareAndAreNotFlattened() throws {
        let doc = try LoomCompiler.compile("VStack { Rect().gradient(colors: [\"red\"]).blur(2).rotation3D(10).mask(\"capsule\").shadow(color: \"black\", radius: 3) Text(\"a\") }")
        XCTAssertEqual(try Document(data: doc.encoded()), doc)
        let rt = LoomRuntime(document: doc)
        _ = rt.flush()
        var rect: Element?
        var text: Element?
        rt.root.forEachDescendant { if $0.kind == .rect { rect = $0 } else if $0.kind == .text { text = $0 } }
        XCTAssertTrue(rect?.style.hasEffects ?? false)
        XCTAssertEqual(rect?.style.blur, 2)
        XCTAssertFalse(text?.style.hasEffects ?? true)
        XCTAssertFalse(Flattener.isFlattenable(rect!))
        XCTAssertLessThanOrEqual(class_getInstanceSize(Element.self), 600)
    }

    func testARowWithSegmentsIsNotFlattened() throws {
        let doc = try LoomCompiler.compile("state tab = 0\nHStack { Text(\"a\"); Segments(titles: [\"A\", \"B\"], binding: $tab) }")
        let rt = LoomRuntime(document: doc)
        _ = rt.flush()
        var text: Element?
        rt.root.forEachDescendant { if $0.kind == .text { text = $0 } }
        XCTAssertTrue(Flattener.isFlattenable(text!))
        XCTAssertFalse(Flattener.isFlattenable(rt.root))
    }
}
