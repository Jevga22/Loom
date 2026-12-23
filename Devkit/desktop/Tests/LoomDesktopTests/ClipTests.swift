@testable import LoomDesktop
import LoomCompiler
import XCTest

final class ClipTests: XCTestCase {
    func testARoundedClipCutsAChildOnlyWhereItReachesACorner() {
        let clip = RoundedClip(rect: CGRect(x: 0, y: 0, width: 200, height: 100), radii: Radii(12))
        let inset = CGRect(x: 16, y: -20, width: 168, height: 40)
        XCTAssertEqual(clip.quad(inset, Radii(8)).rect, inset)
        XCTAssertEqual(clip.quad(inset, Radii(8)).radii, Radii(8))
        let row = CGRect(x: 0, y: -20, width: 200, height: 40)
        var top = Radii()
        top.tl = 12
        top.tr = 12
        XCTAssertEqual(clip.quad(row, Radii()).rect, CGRect(x: 0, y: 0, width: 200, height: 20))
        XCTAssertEqual(clip.quad(row, Radii()).radii, top)
        XCTAssertFalse(clip.quad(row, Radii()).isExact)
        XCTAssertTrue(clip.quad(CGRect(x: 0, y: -20, width: 200, height: 44), Radii()).isExact)
    }

    func testShiftedRowsKeepTheRoundCornersOfTheirContainer() throws {
        func shot(_ rows: String) throws -> Data {
            let source = "ZStack(alignment: .top) { \(rows) }.frame(width: 80, height: 100).cornerRadius(20).clip()"
            let screen = try Screen(document: LoomCompiler.compile(source), title: "", size: CGSize(width: 100, height: 120), state: [:])
            let file = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString + ".png")
            defer { try? FileManager.default.removeItem(at: file) }
            XCTAssertTrue(try Desktop.run(screen, Options(["clip.loom", "--shot", file.path])))
            return try Data(contentsOf: file)
        }
        let whole = try shot("Rect().fill(.accent).fillWidth().fillHeight()")
        for y in [0, 8, 17, 28, 32] {
            XCTAssertEqual(try shot("VStack(spacing: 0) { for i in range(5) { Rect().fill(.accent).frame(height: 33) } }.offset(y: \(-y))"), whole, "\(y)")
        }
    }

    func testAGradientKeepsItsPlaceWhenItsViewIsCut() {
        let g = Gradient(stops: [(0, Ink(1, 0, 0)), (1, Ink(0, 0, 1))], angle: 180)
        let cut = g.moved(from: CGRect(x: 0, y: 0, width: 30, height: 200), to: CGRect(x: 10, y: 50, width: 20, height: 100))
        XCTAssertEqual(cut.stops.map(\.at), [-0.5, 1.5])
        XCTAssertEqual(cut.angle, 180)
    }

    func testTheShownPartOfAViewIsItsShapeInsideTheRoundedClip() {
        func contains(_ p: CGPoint, _ r: CGRect, _ radii: Radii, _ margin: Double) -> Bool {
            let x = min(Double(p.x - r.minX), Double(r.maxX - p.x)), y = min(Double(p.y - r.minY), Double(r.maxY - p.y))
            guard x >= margin, y >= margin else { return false }
            let left = p.x < r.midX, high = p.y < r.midY, radius = high ? (left ? radii.tl : radii.tr) : (left ? radii.bl : radii.br)
            return x >= radius || y >= radius || hypot(radius - x, radius - y) <= radius - margin
        }
        var seed = UInt64(7)
        func random(_ low: Double, _ high: Double) -> Double {
            seed = seed &* 6364136223846793005 &+ 1442695040888963407
            return low + (high - low) * Double(seed >> 33) / Double(1 << 31)
        }
        let clip = RoundedClip(rect: CGRect(x: 10, y: 10, width: 120, height: 100), radii: Radii(20))
        for _ in 0..<300 {
            let view = CGRect(x: random(0, 1) < 0.5 ? 10 : random(-20, 60), y: random(-70, 100), width: random(0, 1) < 0.5 ? 120 : random(40, 160), height: random(24, 90))
            let own = Radii(random(0, 1) < 0.5 ? 0 : random(2, 12)), shape = clip.quad(view, own)
            let pieces = shape.isExact ? [] : clip.pieces(view, own)
            for _ in 0..<60 {
                let p = CGPoint(x: random(10, 130), y: random(10, 110))
                let isShown = shape.isExact ? contains(p, shape.rect, shape.radii, 0)
                    : pieces.contains { $0.area.contains(p) && ($0.isOwn ? contains(p, view, own, 0) : contains(p, clip.rect, clip.radii, 0)) }
                if contains(p, view, own, 0.5), contains(p, clip.rect, clip.radii, 0.5) { XCTAssertTrue(isShown, "\(view) \(own.tl) at \(p)") }
                if !contains(p, view, own, -0.5) || !contains(p, clip.rect, clip.radii, -0.5) { XCTAssertFalse(isShown, "\(view) \(own.tl) at \(p)") }
            }
        }
    }
}
