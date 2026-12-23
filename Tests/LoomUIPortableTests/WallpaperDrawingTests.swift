@testable import LoomUI
import XCTest

final class WallpaperDrawingTests: XCTestCase {
    private let size = CGSize(width: 300, height: 200)
    private let frame = CGRect(x: 0, y: -50, width: 300, height: 300)

    private func steps(_ colors: Int, intensity: Int32? = nil, rotation: Int32? = nil, isDark: Bool = false) -> [LoomWallpaperStep] {
        LoomWallpaperStep.background(CGSize(width: 100, height: 100), colors: colors, intensity: intensity, rotation: rotation, isDark: isDark, in: size)
    }

    func testAPictureWithoutColorsFillsTheBackground() {
        XCTAssertEqual(steps(0), [.picture(frame, softLight: nil, flipped: true)])
        XCTAssertEqual(steps(0, intensity: 80, rotation: 45, isDark: true), [.picture(frame, softLight: nil, flipped: true)])
    }

    func testAPatternLiesOverItsColors() {
        let pattern = LoomWallpaperStep.picture(frame, softLight: 0.5, flipped: false)
        XCTAssertEqual(steps(1), [.color, pattern])
        XCTAssertEqual(steps(2), [.ramp(angle: 0, reversed: false), pattern])
        let mesh = LoomWallpaperStep.mesh(CGRect(x: -100, y: -150, width: 500, height: 500), pixels: CGSize(width: 32, height: 16))
        XCTAssertEqual(steps(3), [mesh, pattern])
        XCTAssertEqual(steps(4), [mesh, pattern])
    }

    func testTheIntensityOfAPatternIsItsOpacity() {
        for (intensity, opacity) in [(100, 1), (30, 0.3), (-30, 0.3), (0, 0)] as [(Int32, CGFloat)] {
            XCTAssertEqual(steps(1, intensity: intensity).last, .picture(frame, softLight: opacity, flipped: false))
        }
    }

    func testADarkPatternCutsTheColorsOutOfBlack() {
        XCTAssertEqual(steps(2, intensity: 30, rotation: 90, isDark: true),
                       [.cutOut(frame), .ramp(angle: 90 * CGFloat.pi / -180, reversed: false), .picture(frame, softLight: nil, flipped: false)])
        XCTAssertEqual(steps(1, isDark: true).map { $0 == .color }, [false, true, false])
    }

    func testAPictureKeepsItsShape() {
        let wide = LoomWallpaperStep.background(CGSize(width: 400, height: 100), colors: 0, intensity: nil, rotation: nil, isDark: false, in: size)
        XCTAssertEqual(wide, [.picture(CGRect(x: -250, y: 0, width: 800, height: 200), softLight: nil, flipped: true)])
        let empty = LoomWallpaperStep.background(.zero, colors: 0, intensity: nil, rotation: nil, isDark: false, in: size)
        XCTAssertEqual(empty, [.picture(CGRect(origin: .zero, size: size), softLight: nil, flipped: true)])
    }

    func testAGradientRunsUpwardsUnlessItIsAMesh() {
        XCTAssertEqual(LoomWallpaperStep.gradient(colors: 2, rotation: 45, in: size), [.ramp(angle: 45 * CGFloat.pi / -180, reversed: true)])
        XCTAssertEqual(LoomWallpaperStep.gradient(colors: 1, rotation: nil, in: size), [.ramp(angle: 0, reversed: true)])
        XCTAssertEqual(LoomWallpaperStep.gradient(colors: 3, rotation: 45, in: size), [.mesh(CGRect(origin: .zero, size: size), pixels: CGSize(width: 32, height: 21))])
    }
}
