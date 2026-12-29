import Foundation
import LoomCore
import XCTest

final class MetalGlassOutlineTests: XCTestCase {
    func testCurvesStartAndEndOnTheirPointsAndStayWithinTheTolerance() throws {
        let a = [3.0, 40], b = [60.0, -20], c = [90.0, 75], d = [140.0, 10]
        let quad = try XCTUnwrap(MetalGlassPathSDF.segments([.move(a), .quad(b, c), .close], tolerance: 0.1))
        let cubic = try XCTUnwrap(MetalGlassPathSDF.segments([.move(a), .cubic(b, c, d), .close], tolerance: 0.1))
        for (outline, end) in [(quad, c), (cubic, d)] {
            XCTAssertEqual(Array(outline.prefix(2)), a.map(Float.init))
            XCTAssertEqual(Array(outline.suffix(4)), (end + a).map(Float.init))
            let pieces = outline.count / 4 - 1
            for i in 0..<pieces {
                let t = (Double(i) + 0.5) / Double(pieces), u = 1 - t
                let curve = (0...1).map { axis -> Double in
                    if outline == quad { return u * u * a[axis] + 2 * u * t * b[axis] + t * t * c[axis] }
                    let first = u * u * u * a[axis] + 3 * u * u * t * b[axis]
                    return first + 3 * u * t * t * c[axis] + t * t * t * d[axis]
                }
                let middle = (0...1).map { Double(outline[i * 4 + $0] + outline[i * 4 + 2 + $0]) / 2 }
                XCTAssertLessThan(hypot(curve[0] - middle[0], curve[1] - middle[1]), 0.101)
            }
        }
    }
}
