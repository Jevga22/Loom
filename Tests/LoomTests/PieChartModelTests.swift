import XCTest
@testable import LoomCore

final class PieChartModelTests: XCTestCase {
    func testSectorsAndParticleLivesHaveTheLayoutThatRustWrites() {
        typealias Sector = PieChartSector
        typealias Life = PieChartParticles.Life
        XCTAssertEqual([\Sector.index, \Sector.count, \Sector.start, \Sector.end, \Sector.radius].map { MemoryLayout<Sector>.offset(of: $0) }, [0, 8, 16, 24, 32])
        XCTAssertEqual([\Life.velocity, \Life.alpha, \Life.scale].map { MemoryLayout<Life>.offset(of: $0) }, [0, 8, 16])
        XCTAssertEqual([MemoryLayout<Sector>.stride, MemoryLayout<Life>.stride], [40, 24])
    }

    func testParticleFramesSpanOneCycle() throws {
        XCTAssertEqual(PieChartParticles.tracks.count * PieChartParticles.instances, PieChartParticles.count)
        let track = try XCTUnwrap(PieChartParticles.tracks.first)
        var last = 0.0
        var frames = 0
        let duration = track.frames { life, start, end, from, to in
            XCTAssertEqual(start, CGPoint(x: 142, y: 100))
            XCTAssertEqual(end, CGPoint(x: 210, y: 100))
            XCTAssertEqual(life.duration * Double(life.velocity), 68, accuracy: 1e-8)
            XCTAssertEqual(from, last)
            XCTAssertGreaterThan(to, from)
            last = to
            frames += 1
        }
        XCTAssertEqual(frames, PieChartParticles.lives)
        XCTAssertEqual(last, 1)
        XCTAssertGreaterThan(duration, 0)
    }

    func testStyleInitializerMapsDefaultsAndOverrides() {
        let element = Element(node: 0, kind: .pieChart)
        (element.storedStyle.steps, element.storedStyle.text, element.storedStyle.lineWidth, element.storedStyle.borderColor) = (Value.list([.record(["id": .string("a"), "count": .double(4)])]), "4", 3, .token("edge"))
        let model = PieChartModel<String, String, String>(style: element.style, dark: true, particleScale: 3, color: { $0?.string ?? $1 }, badge: { $0.asString }, particle: { $0 })
        XCTAssertEqual([model.items.first?.color, model.stroke, model.textColor, model.labelColor, model.tooltipTint], ["accent", "edge", "text", "white", PieChartBubble.tint.string])
        XCTAssertEqual([model.strokeWidth, model.particleScale, model.dark ? 1 : 0], [3, 3, 1])
        let plain = PieChartModel<String, String, String>(style: Element(node: 1, kind: .pieChart).style, color: { $0?.string ?? $1 }, badge: { $0.asString }, particle: { $0 })
        XCTAssertEqual(plain.stroke, "background")
        XCTAssertEqual(plain.strokeWidth, 1)
    }
}
