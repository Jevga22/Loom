@testable import LoomCompiler
import LoomCore
import XCTest

final class SVGNestedClipTests: XCTestCase {
    private let half = "<clipPath id='half'><rect width='30' height='60'/></clipPath>"
    private let red = "<rect width='60' height='60' fill='red' clip-path='url(#round)'/>"

    private func compile(_ body: String) throws -> (content: VectorContent, warnings: [String]) {
        let result = try LoomSVG.compile("<svg viewBox='0 0 60 60'>\(body)</svg>")
        return (result.vector.content, result.warnings)
    }

    private func outline(_ c: VectorContent, clip: Int32) -> [Float] {
        let k = c.clips[Int(clip)], shape = c.clipNodes[Int(k.start)]
        return Array(c.points[Int(shape.pointStart)..<Int(shape.pointStart) + 2])
    }

    func testAClipOnAClipPathBecomesAnOuterGroup() throws {
        let (c, warnings) = try compile("<defs>\(half)<clipPath id='round' clip-path='url(#half)'><circle cx='30' cy='30' r='25'/></clipPath></defs>\(red)")
        XCTAssertEqual(c.nodes.map(\.group), [true, false])
        XCTAssertEqual(c.nodes[0].end, 2)
        XCTAssertEqual(outline(c, clip: c.nodes[0].clip), [0, 0])
        XCTAssertNotEqual(c.nodes[0].clip, c.nodes[1].clip)
        XCTAssertEqual(warnings, [])
        XCTAssertNil(c.validate(.app))
    }

    func testAChainOfClipsKeepsItsOrderAndMovesTheElementOnce() throws {
        let (c, _) = try compile("""
        <defs><clipPath id='top'><rect width='60' height='20'/></clipPath>
        <clipPath id='half' clip-path='url(#top)'><rect width='30' height='60'/></clipPath>
        <clipPath id='round' clip-path='url(#half)'><circle cx='30' cy='30' r='25'/></clipPath></defs>
        <g transform='translate(5 0)' clip-path='url(#round)' opacity='.5'><rect width='60' height='60' fill='red'/></g>
        """)
        XCTAssertEqual(c.nodes.map(\.group), [true, true, true, false])
        XCTAssertEqual(c.nodes.map(\.end), [4, 4, 4, 4])
        XCTAssertEqual(c.transform(c.nodes[0].transform).tx, 5)
        XCTAssertEqual(c.nodes[1...].map(\.transform), [-1, -1, -1])
        XCTAssertEqual(c.nodes.map(\.opacity), [1, 1, 0.5, 1])
        XCTAssertEqual(Set(c.nodes[..<3].map(\.clip)).count, 3)
    }

    func testAMovedClipPathMovesTheClipPutOnIt() throws {
        let (c, _) = try compile("<defs>\(half)<clipPath id='round' clip-path='url(#half)' transform='translate(10 0)'><circle cx='30' cy='30' r='25'/></clipPath></defs>\(red)<rect width='60' height='60' fill='blue' clip-path='url(#half)'/>")
        XCTAssertEqual(c.transform(c.clips[Int(c.nodes[0].clip)].transform).tx, 10)
        XCTAssertEqual(c.transform(c.clips[Int(c.nodes[2].clip)].transform).tx, 0)
    }

    func testAUsedElementAndTheClipsAroundItMoveTogether() throws {
        let defs = "<defs>\(half)<clipPath id='round' clip-path='url(#half)'><circle cx='30' cy='30' r='25'/></clipPath><rect id='red' width='60' height='60' fill='red'/></defs>"
        let (c, _) = try compile(defs + "<use href='#red' x='5' y='7' clip-path='url(#round)'/>")
        XCTAssertEqual(c.nodes.map(\.group), [true, true, false])
        XCTAssertEqual(c.transform(c.nodes[0].transform), CGAffineTransform(translationX: 5, y: 7))
        XCTAssertEqual(c.nodes[1...].map { c.transform($0.transform) }, [.identity, .identity])
        let (nested, _) = try compile(defs + "<svg x='10' width='30' height='30' viewBox='0 0 60 60' clip-path='url(#round)'><use href='#red'/></svg>")
        XCTAssertEqual(c.nodes.count, nested.nodes.count)
        XCTAssertEqual(nested.transform(nested.nodes[0].transform), CGAffineTransform(a: 0.5, b: 0, c: 0, d: 0.5, tx: 10, ty: 0))
    }

    func testAClipOnTheOnlyShapeOfAClipPathIsKept() throws {
        let shape = "<circle cx='.5' cy='.5' r='.5' transform='translate(.25 0)' clip-path='url(#left)'/>"
        let (c, warnings) = try compile("<defs><clipPath id='left'><rect width='.5' height='1'/></clipPath><clipPath id='round' clipPathUnits='objectBoundingBox'>\(shape)</clipPath></defs>\(red)")
        XCTAssertEqual(c.nodes.map(\.group), [true, false])
        let outer = c.clips[Int(c.nodes[0].clip)]
        XCTAssertFalse(outer.userSpace)
        XCTAssertEqual(c.transform(outer.transform).tx, 0.25)
        XCTAssertEqual(warnings, [])
    }

    func testAClipOnOneOfSeveralShapesIsReported() throws {
        let (c, warnings) = try compile("<defs>\(half)<clipPath id='round'><circle cx='30' cy='30' r='25' clip-path='url(#half)'/><rect x='40' width='20' height='20'/></clipPath></defs>\(red)")
        XCTAssertEqual(c.nodes.count, 1)
        XCTAssertEqual(warnings, ["clip-path on one of several shapes in a clipPath is ignored"])
    }

    func testAnEmptyOuterClipHidesTheElementAndACycleEnds() throws {
        let (hidden, _) = try compile("<defs><clipPath id='none'></clipPath><clipPath id='round' clip-path='url(#none)'><circle cx='30' cy='30' r='25'/></clipPath></defs>\(red)")
        let clip = hidden.clips[Int(hidden.nodes[0].clip)]
        XCTAssertEqual(clip.start, clip.end)
        let (_, warnings) = try compile("<defs><clipPath id='half' clip-path='url(#round)'><rect width='30' height='60'/></clipPath><clipPath id='round' clip-path='url(#half)'><circle cx='30' cy='30' r='25'/></clipPath></defs>\(red)")
        XCTAssertEqual(warnings, ["a clip-path cycle is ignored"])
    }

    func testAnElementThatDrawsNothingLeavesNoGroups() throws {
        let (c, _) = try compile("<defs>\(half)<clipPath id='round' clip-path='url(#half)'><circle cx='30' cy='30' r='25'/></clipPath></defs><g clip-path='url(#round)'></g>")
        XCTAssertEqual(c.nodes.count, 0)
    }
}
