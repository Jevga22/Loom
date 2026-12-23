import AppKit
import XCTest
@testable import LoomCompiler
@testable import LoomCore
@testable import LoomTools
@testable import LoomUI

final class ImageSizeTests: XCTestCase {
    private func image(_ width: Int, _ height: Int) -> CGImage {
        let ctx = CGContext(data: nil, width: width, height: height, bitsPerComponent: 8, bytesPerRow: 0, space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
        ctx.fill(CGRect(x: 0, y: 0, width: width, height: height))
        return ctx.makeImage()!
    }

    private func theme(_ image: CGImage, imageScale: CGFloat?) -> LoomTheme {
        var theme = LoomTheme.light
        theme.images = { $0 == "icon.probe" ? image : nil }
        theme.imageScale = imageScale
        return theme
    }

    private let source = """
    state name = "icon.probe"
    VStack(alignment: .leading) {
        Image(name).id("image")
        Text(imageSize(name) == nil ? "nil" : str(imageSize(name)[0]) + "x" + str(imageSize(name)[1])).id("size")
    }
    """

    private func text(_ view: LoomView) -> String? { view.element(id: "size")?.style.text }

    func testEqualsTheFrameOfTheUnframedImageAtEveryImageScale() throws {
        for scale in [nil, 1, 2, 3] as [CGFloat?] {
            let view = LoomView(document: try LoomCompiler.compile(source), theme: theme(image(30, 42), imageScale: scale), frame: NSRect(x: 0, y: 0, width: 200, height: 200))
            view.updateNow()
            let frame = try XCTUnwrap(view.element(id: "image")).frame
            XCTAssertEqual(text(view), "\(Int(frame.width))x\(Int(frame.height))", "\(String(describing: scale))")
            view.runtime.set("name", .string("icon.unknown"))
            view.updateNow()
            XCTAssertEqual(text(view), "nil")
        }
    }

    func testFollowsTheThemeAndTheHostImageSource() throws {
        let view = LoomView(document: try LoomCompiler.compile(source), theme: theme(image(30, 42), imageScale: 2), frame: NSRect(x: 0, y: 0, width: 200, height: 200))
        view.updateNow()
        XCTAssertEqual(text(view), "15x21")
        view.theme = theme(image(20, 10), imageScale: 2)
        view.updateNow()
        XCTAssertEqual(text(view), "10x5")
        let images = SizedImages()
        view.images = images
        view.runtime.set("name", .string("peer:probe"))
        view.updateNow()
        XCTAssertEqual(text(view), "11x13")
    }

    func testFollowsTheThemeInALayerHost() throws {
        let host = LoomLayerHost(document: try LoomCompiler.compile(source), theme: theme(image(30, 42), imageScale: 2), size: CGSize(width: 200, height: 200))
        host.updateNow()
        XCTAssertEqual(host.element(id: "size")?.style.text, "15x21")
        host.theme = theme(image(20, 10), imageScale: 2)
        host.updateNow()
        XCTAssertEqual(host.element(id: "size")?.style.text, "10x5")
    }

    private final class SizedImages: LoomImageSource {
        func handles(_ name: String) -> Bool { name.hasPrefix("peer:") }
        func loadImage(_ name: String, size: CGSize, scale: CGFloat, update: @escaping (CGImage?, Bool) -> Void) -> LoomImageRequest? { nil }
        func imageSize(_ name: String, scale: CGFloat) -> CGSize? { CGSize(width: 11, height: 13) }
    }

    private final class LoadingImages: LoomImageSource {
        var loads: [CGSize] = []
        func handles(_ name: String) -> Bool { name.hasPrefix("photo:") }
        func loadImage(_ name: String, size: CGSize, scale: CGFloat, update: @escaping (CGImage?, Bool) -> Void) -> LoomImageRequest? {
            loads.append(size)
            return LoomImageRequest {}
        }
    }

    func testAPhotoThatFillsItsBoxIsLoadedOnlyAtTheSizeItIsShown() throws {
        let images = LoadingImages()
        let view = LoomView(document: try LoomCompiler.compile("""
        VStack { ZStack { Image("photo:1").contentMode("fill").fillWidth().fillHeight() }.frame(width: 120, height: 80).clip() }
        """), frame: NSRect(x: 0, y: 0, width: 200, height: 200), images: images)
        view.updateNow()
        XCTAssertEqual(images.loads, [CGSize(width: 120, height: 80)])
    }

    func testAPhotoInAGridTileIsLoadedOnlyAtTheSizeItIsShown() throws {
        let images = LoadingImages()
        let view = LoomView(document: try LoomCompiler.compile("""
        component Photo(name) {
            ZStack { Rect(); Image(name).contentMode("fill").fillWidth().fillHeight().id(name) }.clip()
        }
        ScrollView {
            LazyGrid(columns: 2, spacing: 0) {
                for i in range(3) key i {
                    ZStack(alignment: .bottomTrailing) {
                        Photo(name: "photo:\\(i)").fillWidth().fillHeight()
                        Text("0:12").margin(5)
                    }.frame(width: "100%").aspect(1)
                }
            }
        }
        """), frame: NSRect(x: 0, y: 0, width: 200, height: 200), images: images)
        view.updateNow()
        XCTAssertEqual(images.loads, Array(repeating: CGSize(width: 100, height: 100), count: 3))
        XCTAssertEqual(view.element(id: "photo:2")?.frame, CGRect(x: 0, y: 0, width: 100, height: 100))
    }

    func testAMediaTileLoadsItsPhotoOnlyAtTheSizeItIsShown() throws {
        let images = LoadingImages()
        let view = LoomView(document: try LoomCompiler.compile("""
        state name = "photo:1"
        VStack(spacing: 0, alignment: .leading) {
            ZStack {
                ZStack { Rect().fillWidth().fillHeight(); Image(name).contentMode("fill").fillWidth().fillHeight() }.clip().fillWidth().fillHeight()
                Text("0:42")
            }.frame(width: "50%").aspect(2)
        }
        """), frame: NSRect(x: 0, y: 0, width: 300, height: 300), images: images)
        view.updateNow()
        XCTAssertEqual(images.loads, [CGSize(width: 150, height: 75)])
        view.runtime.set("name", .string("photo:2"))
        view.updateNow()
        XCTAssertEqual(images.loads, [CGSize(width: 150, height: 75), CGSize(width: 150, height: 75)])
    }

    func testAThemePictureThatFillsItsBoxStillBringsTheNewTheme() throws {
        let view = LoomView(document: try LoomCompiler.compile("""
        state more = false
        VStack {
            ZStack { Image("icon.probe").fillWidth().fillHeight() }.frame(width: 60, height: 60)
            if more { Image("icon.probe").id("late") }
        }
        """), theme: theme(image(30, 42), imageScale: 2), frame: NSRect(x: 0, y: 0, width: 200, height: 200))
        view.updateNow()
        view.theme = theme(image(20, 10), imageScale: 2)
        view.updateNow()
        view.runtime.set("more", .bool(true))
        view.updateNow()
        XCTAssertEqual(view.element(id: "late")?.frame.size, CGSize(width: 10, height: 5))
    }

    func testAnswersFromTheExportedThemeInLoomTestAndLoomShot() throws {
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent("loom-image-size-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        addTeardownBlock { try FileManager.default.removeItem(at: folder) }
        LoomTheme.exportThemes([("day", theme(image(30, 42), imageScale: nil))], to: folder.appendingPathComponent("theme"), imageNames: ["icon.probe"])
        try source.write(to: folder.appendingPathComponent("probe.loom"), atomically: true, encoding: .utf8)
        try """
        test "theme image size" {
            expect(element("size").text == "15x21")
            expect(imageSize("icon.probe") == [15, 21])
            expect(imageSize("icon.unknown") == nil)
            set(name: "icon.unknown")
            expect(element("size").text == "nil")
        }
        """.write(to: folder.appendingPathComponent("probe.test.loom"), atomically: true, encoding: .utf8)
        let profile = LoomHostProfile(name: "Probe", prelude: { nil }, libraries: { LoomLibraries.standard }, tooling: LoomHostTooling(themeDirectory: "theme"))
        let tools = LoomDeveloperTools(root: folder, profile: profile)
        let report = try tools.test(folder.appendingPathComponent("probe.test.loom"))
        XCTAssertEqual(report.tests.compactMap(\.error), [])
        XCTAssertEqual(report.passed, 1)
        let tree = try tools.tree(folder.appendingPathComponent("probe.loom"))
        XCTAssertTrue("\(tree)".contains("15x21"))
        XCTAssertGreaterThan(try tools.shot(folder.appendingPathComponent("probe.loom"), to: folder.appendingPathComponent("probe.png"))["width"] as? Int ?? 0, 0)
    }
}
