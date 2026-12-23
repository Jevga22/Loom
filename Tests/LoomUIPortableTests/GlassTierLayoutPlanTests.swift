import XCTest
import LoomGeometry
@testable import LoomUI

final class GlassTierLayoutPlanTests: XCTestCase {
    private final class Layer {
        let isContent: Bool
        init(_ isContent: Bool) { self.isContent = isContent }
    }

    private func ids(_ layers: [Layer]) -> [ObjectIdentifier] { layers.map(ObjectIdentifier.init) }

    private func placed(_ host: Layer, _ position: LoomGlassTierPosition, in layers: [Layer]) -> [ObjectIdentifier] {
        var others = layers.filter { $0 !== host }
        switch position {
        case .keep: return ids(layers)
        case .top: others.append(host)
        case let .at(index): others.insert(host, at: index)
        case let .below(index): others.insert(host, at: others.firstIndex { $0 === layers[index] } ?? others.count)
        }
        return ids(others)
    }

    private func forEveryStack(_ check: (_ host: Layer, _ others: [Layer], _ layers: [Layer]) -> Void) {
        for count in 0...4 {
            for kinds in 0..<(2 << count) {
                for place in -1...count {
                    let host = Layer(kinds & (1 << count) != 0), others = (0..<count).map { Layer(kinds & (1 << $0) != 0) }
                    var layers = others
                    if place >= 0 { layers.insert(host, at: place) }
                    check(host, others, layers)
                }
            }
        }
    }

    func testABlendingTierSitsRightBelowTheFirstContent() {
        forEveryStack { host, others, layers in
            let content = others.firstIndex(where: \.isContent) ?? others.count
            let expected = ids(others[..<content] + [host] + others[content...])
            let position = LoomGlassTierLayoutPlan.blendingPosition(of: host, in: layers, isContent: \.isContent)
            XCTAssertEqual(placed(host, position, in: layers), expected)
            XCTAssertEqual(position == .keep, ids(layers) == expected)
        }
    }

    func testAnyOtherTierSitsAtItsIndex() {
        forEveryStack { host, others, layers in
            for index in 0...others.count {
                let expected = ids(others[..<index] + [host] + others[index...])
                let position = LoomGlassTierLayoutPlan.position(of: host, at: index, in: layers)
                XCTAssertEqual(placed(host, position, in: layers), expected)
                XCTAssertEqual(position == .keep, ids(layers) == expected)
            }
        }
    }

    func testOnlyABlendingTierWaitsAndOnlyForANewWidth() {
        func resize(_ width: CGFloat, _ height: CGFloat, to next: CGSize, blends: Bool = true) -> LoomGlassTierResize {
            LoomGlassTierLayoutPlan.resize(from: CGSize(width: width, height: height), to: next, blends: blends)
        }
        let next = CGSize(width: 100, height: 40)
        XCTAssertEqual(resize(100, 40, to: next), .keep)
        XCTAssertEqual(resize(100, 40, to: next, blends: false), .keep)
        XCTAssertEqual(resize(80, 40, to: next), .wait)
        XCTAssertEqual(resize(120, 40, to: next), .wait)
        XCTAssertEqual(resize(80, 40, to: next, blends: false), .now)
        XCTAssertEqual(resize(80, 50, to: next), .now)
        XCTAssertEqual(resize(100, 50, to: next), .now)
        XCTAssertEqual(resize(0, 40, to: next), .now)
        XCTAssertEqual(resize(100, 40, to: CGSize(width: 0, height: 40)), .now)
    }

    func testKeptBoundsAndMemberFit() {
        let kept = LoomGlassTierLayoutPlan.keptBounds(currentWidth: 120, nextWidth: 80, height: 40)
        XCTAssertEqual(kept, CGRect(x: 0, y: 0, width: 80, height: 40))
        XCTAssertTrue(LoomGlassTierLayoutPlan.allMembersFit(kept: kept, frames: [.null, CGRect(x: 10, y: 5, width: 60, height: 30)]))
        XCTAssertFalse(LoomGlassTierLayoutPlan.allMembersFit(kept: kept, frames: [CGRect(x: 10, y: 5, width: 80, height: 30)]))
    }

    func testTierAndPoolLimits() {
        XCTAssertTrue(LoomGlassTierLayoutPlan.canAllocateTier(existingCount: 2))
        XCTAssertFalse(LoomGlassTierLayoutPlan.canAllocateTier(existingCount: 3))
        XCTAssertTrue(LoomGlassTierLayoutPlan.shouldPoolTier(poolCount: 15))
        XCTAssertFalse(LoomGlassTierLayoutPlan.shouldPoolTier(poolCount: 16))
    }
}
