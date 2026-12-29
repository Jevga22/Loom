import XCTest
@testable import Loom3D

final class AsciiBridge3DTests: XCTestCase {
    func testDrawFillsThePictureAndAnIncompleteFrameLeavesItEmpty() {
        var frame = AsciiInput3D(width: 18, height: 16, cols: 3, rows: 2, pixels: Array(repeating: 160, count: 18 * 16 * 4),
                                 depth: Array(repeating: 0.5, count: 18 * 16),
                                 info: Array(repeating: SIMD4(255, AsciiNodeStyle.standardDetail.rawValue, 0, 128), count: 18 * 16),
                                 config: Ascii3DConfig())
        frame.fineLevel = 2
        frame.fineRects = [SIMD4(0, 0, 2, 2)]
        let atlas = AsciiMasks3D(slot: SIMD2(6, 10), config: frame.config) { _, w, h, _ in Array(repeating: 180, count: w * h) }
        let small = AsciiMasks3D(slot: SIMD2(3, 5), config: frame.config) { _, w, h, _ in Array(repeating: 90, count: w * h) }
        var pass = AsciiBridge3D(), pixels: [UInt8] = [], pictures = Set<[UInt8]>()
        for fine in [nil, small] {
            XCTAssertTrue(pass.draw(frame, width: 17, height: 19, atlas: atlas, fine: fine, pixels: &pixels))
            XCTAssertEqual(pixels.count, 17 * 19 * 4)
            pictures.insert(pixels)
        }
        XCTAssertEqual(pictures.count, 2)
        frame.info.removeLast()
        XCTAssertFalse(pass.draw(frame, width: 17, height: 19, atlas: atlas, fine: small, pixels: &pixels))
        XCTAssertTrue(pixels.isEmpty)
    }

    func testDrawReusesOnePassAcrossFineAndOrdinaryFramesWithDifferentFonts() {
        var random = AsciiRandom(state: 402)
        var frame = asciiFrame(&random, cols: 3, rows: 2, width: 18, height: 16)
        for i in frame.info.indices { frame.info[i].y = AsciiNodeStyle.standardDetail.rawValue }
        let atlas = AsciiMasks3D(slot: SIMD2(6, 10), config: frame.config) { _, w, h, _ in
            Array(repeating: 180, count: w * h)
        }
        let small = AsciiMasks3D(slot: SIMD2(3, 5), config: frame.config) { text, w, h, _ in
            text == "#" || text == " " ? Array(repeating: text == "#" ? 255 : 0, count: w * h) : nil
        }
        XCTAssertNotEqual(atlas.glyphs.ramp.count, small.glyphs.ramp.count)
        var pass = AsciiBridge3D()
        var cells = AsciiCells3D()
        var actual: [UInt8] = []
        for level in [2, 1, 2] {
            frame.fineLevel = level
            frame.fineRects = level == 1 ? [] : [SIMD4(0, 0, 2, 2)]
            let fine = level == 1 ? nil : small
            let coarse = cells.analyze(frame, glyphs: atlas.glyphs)
            let detail = cells.refine(frame, glyphs: small.glyphs, parent: coarse)
            XCTAssertEqual(detail.count, level == 1 ? 0 : 16)
            let image = AsciiImage3D(frame: frame, atlas: atlas, coarse: coarse, fine: fine, detail: detail)
            XCTAssertTrue(pass.draw(frame, width: 17, height: 19, atlas: atlas, fine: fine, pixels: &actual))
            var expected: [UInt8] = []
            image.compose(width: 17, height: 19, pixels: &expected)
            XCTAssertEqual(actual, expected)
            var broken = frame
            broken.info.removeLast()
            XCTAssertFalse(pass.draw(broken, width: 17, height: 19, atlas: atlas, fine: fine, pixels: &actual))
            XCTAssertTrue(actual.isEmpty)
        }
    }

    func testTurningOffEdgesReleasesTheCellBuffers() {
        var random = AsciiRandom(state: 7)
        var frame = asciiFrame(&random, cols: 1, rows: 1, width: 6, height: 8)
        let glyphs = AsciiGlyphSet(config: frame.config) { _ in true }
        var cells = AsciiCells3D()
        XCTAssertEqual(cells.analyze(frame, glyphs: glyphs).count, 1)
        XCTAssertGreaterThan(cells.bytes, 0)
        frame.config.edges = false
        frame.config.outline = 0
        frame.depth = []
        XCTAssertEqual(cells.analyze(frame, glyphs: glyphs).count, 1)
        XCTAssertEqual(cells.bytes, 0)
    }

    func testClearingEdgeScratchReleasesItsBuffers() {
        var random = AsciiRandom(state: 7)
        let frame = asciiFrame(&random, cols: 1, rows: 1, width: 6, height: 8)
        var scratch = AsciiEdges3D.Scratch()
        var result: [UInt8] = [9, 9, 9]
        AsciiEdges3D.run(frame, scratch: &scratch, into: &result)
        XCTAssertEqual(result.count, frame.width * frame.height)
        XCTAssertGreaterThan(scratch.bytes, 0)
        scratch.clear()
        XCTAssertEqual(scratch.bytes, 0)
    }

    func testAsciiRasterStagesOnlyOneBandPerLaneAndKeepsTheLastPartialBand() {
        let width = 512, height = 16 * RasterLane3D.bandHeight + 7
        let raster = SceneRaster3D()
        var view = SceneView3D()
        view.ascii = true
        view.background = 0xFF00_00FF
        XCTAssertTrue(raster.begin(view, width: width, height: height))
        raster.finish()
        XCTAssertLessThan(raster.bytes, width * height * 20)
        view.background = 0xFF00_FF00
        XCTAssertTrue(raster.begin(view, width: width, height: height))
        raster.finish(3..<17)
        for row in 0..<height {
            let i = (row + 1) * width - 1
            let color: [UInt8] = row < 3 * RasterLane3D.bandHeight ? [255, 0, 0, 255] : [0, 255, 0, 255]
            XCTAssertEqual(Array(raster.pixels[i * 4..<(i + 1) * 4]), color)
            XCTAssertEqual(raster.asciiInfo[i], AsciiBuffer3D.clear)
            XCTAssertEqual(raster.asciiDepth[i], 1)
        }
    }
}

private struct AsciiRandom {
    var state: UInt64

    mutating func below(_ count: Int) -> Int {
        state = state &* 6364136223846793005 &+ 1442695040888963407
        return Int((state >> 33) % UInt64(count))
    }

    mutating func unit() -> Float { Float(below(4096)) / 4095 }
    mutating func byte() -> UInt8 { UInt8(below(256)) }
}

private func asciiFrame(_ random: inout AsciiRandom, cols: Int, rows: Int, width: Int, height: Int) -> AsciiInput3D {
    var input = AsciiInput3D(width: width, height: height, cols: cols, rows: rows, pixels: [], depth: [], info: [], config: Ascii3DConfig())
    let isSmooth = random.below(3) == 0
    for y in 0..<height {
        for x in 0..<width {
            let block = (x / 5 + y / 3) % 3, isNoise = random.below(4) == 0
            input.depth.append(isNoise ? random.unit() : isSmooth ? 0.5 + Float(x) * 0.001 : [0.2, 0.6, 1][block])
            input.info.append(SIMD4(random.byte(), isNoise ? UInt8(random.below(8)) : UInt8(block), UInt8(random.below(3)), isNoise ? random.byte() : UInt8(block * 90)))
            input.pixels += isNoise ? [random.byte(), random.byte(), random.byte(), 255] : [UInt8(block * 100), 80, UInt8(block * 60), 255]
        }
    }
    input.sets = [AsciiNodeSets.defaults, F4(0.7, 0.4, 1, 1), F4(1.6, 0, 0, 1)]
    input.tints = [.zero, F4(0.6, 0.1, -0.1, 0.7), .zero]
    return input
}
