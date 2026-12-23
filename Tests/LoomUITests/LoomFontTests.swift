import AppKit
import XCTest
@testable import LoomCore
@testable import LoomUI

final class LoomFontTests: XCTestCase {
    private let weights: [(LoomFontWeight, NSFont.Weight)] = [
        (.ultraLight, .ultraLight), (.thin, .thin), (.light, .light), (.regular, .regular), (.medium, .medium),
        (.semibold, .semibold), (.bold, .bold), (.heavy, .heavy), (.black, .black),
    ]

    func testFactoriesReturnTheSystemFonts() {
        for size: CGFloat in [9, 13, 13.5, 28] {
            XCTAssertEqual(LoomFont.systemFont(ofSize: size) as NSFont, NSFont.systemFont(ofSize: size))
            XCTAssertEqual(LoomFont.boldSystemFont(ofSize: size) as NSFont, NSFont.boldSystemFont(ofSize: size))
            for (weight, native) in weights {
                XCTAssertEqual(LoomFont.systemFont(ofSize: size, weight: weight) as NSFont, NSFont.systemFont(ofSize: size, weight: native))
                XCTAssertEqual(LoomFont.monospacedDigitSystemFont(ofSize: size, weight: weight) as NSFont, NSFont.monospacedDigitSystemFont(ofSize: size, weight: native))
                XCTAssertEqual(LoomFont.monospacedSystemFont(ofSize: size, weight: weight) as NSFont, NSFont.monospacedSystemFont(ofSize: size, weight: native))
                XCTAssertEqual(LoomFont.loomMonospaced(ofSize: size, weight: weight) as NSFont, NSFont.monospacedSystemFont(ofSize: size, weight: native))
            }
        }
    }

    func testFontsMadeOnManyThreadsHaveTheRightFace() {
        let factories: [(String, (CGFloat, LoomFontWeight) -> LoomFont)] = [
            ("monospacedSystemFont", { .monospacedSystemFont(ofSize: $0, weight: $1) }),
            ("loomMonospaced", { .loomMonospaced(ofSize: $0, weight: $1) }),
            ("monospaced design", { LoomFont.systemFont(ofSize: $0, weight: $1).designed("monospaced", size: $0) }),
            ("rounded design", { LoomFont.systemFont(ofSize: $0, weight: $1).designed("rounded", size: $0) }),
            ("serif design", { LoomFont.systemFont(ofSize: $0, weight: $1).designed("serif", size: $0) }),
        ]
        let lock = NSLock()
        for (name, font) in factories {
            let faces = weights.map { weight in autoreleasepool { font(13, weight.0).fontName } }
            var wrong = 0
            for round in 0..<10 {
                DispatchQueue.concurrentPerform(iterations: 72) { index in
                    let face = autoreleasepool { font(CGFloat(10 + (round * 7 + index) % 50), weights[index % 9].0).fontName }
                    if face != faces[index % 9] { lock.withLock { wrong += 1 } }
                }
            }
            XCTAssertEqual(wrong, 0, "\(name): fonts without a face or with another one, of 720")
        }
    }

    func testALostFontIsMadeAgainAndReplacesTheKeptOne() {
        let faces = LoomKeptFaces()
        weak var kept: NSFont?
        weak var madeAgain: NSFont?
        autoreleasepool {
            kept = faces.font { NSFont.systemFont(ofSize: 41.5) }.map { $0 as NSFont }
            var calls = 0
            madeAgain = faces.font {
                calls += 1
                return calls < 3 ? nil : NSFont.systemFont(ofSize: 42.5)
            }.map { $0 as NSFont }
            XCTAssertEqual(calls, 3)
        }
        XCTAssertNil(kept)
        XCTAssertEqual(madeAgain?.pointSize, 42.5)
        XCTAssertNil(faces.font { nil })
    }

    func testFontsOfManySizesAndWeightsAreReleased() {
        final class Made { weak var font: NSFont? }
        func alive(_ font: (Int) -> LoomFont) -> Int {
            let all = (0..<500).map { index in
                autoreleasepool { () -> Made in
                    let made = Made()
                    made.font = font(index) as NSFont
                    return made
                }
            }
            return all.filter { $0.font != nil }.count
        }
        XCTAssertLessThanOrEqual(alive { .monospacedSystemFont(ofSize: 20 + CGFloat($0) * 0.25, weight: .medium) }, 1)
        XCTAssertLessThanOrEqual(alive { LoomFont.systemFont(ofSize: 20 + CGFloat($0) * 0.25, weight: .medium).designed("rounded", size: 20 + CGFloat($0) * 0.25) }, 1)
        XCTAssertLessThanOrEqual(alive { .monospacedSystemFont(ofSize: 13, weight: LoomFontWeight(rawValue: CGFloat($0) / 1000)) }, LoomKeptFaces.limit)
    }

    func testMetricsMatchTheNativeFont() throws {
        for native in [NSFont.systemFont(ofSize: 13), try XCTUnwrap(NSFont(name: "Georgia", size: 14)), try XCTUnwrap(NSFont(name: "Menlo-Regular", size: 11.5))] {
            let font = native as LoomFont
            XCTAssertEqual([font.pointSize, font.ascender, font.descender, font.leading, font.capHeight, font.xHeight],
                           [native.pointSize, native.ascender, native.descender, native.leading, native.capHeight, native.xHeight])
            XCTAssertEqual(font.fontName, native.fontName)
            XCTAssertEqual(font.resized(20).pointSize, 20)
            XCTAssertEqual(font.resized(20) as NSFont, NSFont(descriptor: native.fontDescriptor, size: 20))
        }
    }

    func testAttributeValuesAcceptOnlyFonts() {
        XCTAssertEqual(LoomFont.attribute(NSFont.systemFont(ofSize: 13)), LoomFont.systemFont(ofSize: 13))
        XCTAssertEqual(LoomFont.attribute(LoomFont.systemFont(ofSize: 13)), LoomFont.systemFont(ofSize: 13))
        XCTAssertNil(LoomFont.attribute(NSColor.red))
        XCTAssertNil(LoomFont.attribute(nil))
    }

    func testImagesCompareByIdentity() throws {
        let context = try XCTUnwrap(LoomRasterSpace.context(width: 4, height: 2))
        let bitmap = try XCTUnwrap(context.makeImage())
        let image = LoomImage(bitmap, size: CGSize(width: 2, height: 1))
        XCTAssertEqual(image, image)
        XCTAssertNotEqual(image, LoomImage(bitmap, size: CGSize(width: 2, height: 1)))
        XCTAssertEqual(image.size, CGSize(width: 2, height: 1))
        XCTAssertEqual(image.cgImage(scale: 2)?.width, 4)
        XCTAssertNil(LoomImage(data: Data([1, 2, 3])))
    }
}
