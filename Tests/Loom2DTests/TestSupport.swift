import CLoomBridge
import LoomBridge
import LoomCore
@testable import LoomUI
@testable import Loom2D
@testable import LoomTools
import XCTest

class Loom2DTestCase: XCTestCase {
    override func setUp() {
        super.setUp()
        Loom2D.install()
    }
}

enum GalleryFixtures {
    static let pages = LoomDemoCatalog.read(
        URL(fileURLWithPath: #filePath).deletingLastPathComponent().appendingPathComponent("../Fixtures")
    ).engine

    static func page(_ id: String) -> LoomGalleryPage? {
        pages.first { $0.id == id }
    }
}

extension LoomPhysicsPlugin {
    var usage: LoomPhysicsUsage {
        view?.runtime.handle?.use(loom_page_physics_usage) ?? .init()
    }

    var runStats: LoomPhysicsRunStats {
        let continuous = usage.continuous
        return view?.runtime.handle?.use { loom_page_physics_run($0, continuous) } ?? .init()
    }

    var frozen: Bool { Int(runStats.pause) >= LoomPhysicsIdle }

    func solver() throws -> (bodies: Int, held: Bool) {
        var r = try XCTUnwrap(view?.runtime.handle?.observe([.string("physicsStats")]))
        _ = try XCTUnwrap(r.count())
        let count = try XCTUnwrap(r.count())
        _ = try XCTUnwrap(r.integer(8))
        _ = try XCTUnwrap(r.integer(8))
        return (count, try XCTUnwrap(r.byte()) == 1)
    }

    func sample(_ id: String, _ key: String) -> Double {
        query("p2d.body", [.string(id)]).asRecord?[key]?.asDouble ?? .nan
    }

    func checkPositions(_ count: Int, file: StaticString = #filePath, line: UInt = #line) {
        var found = 0
        for i in 0..<count {
            let body = query("p2d.body", [.string("r\(i)")])
            if body == .null { continue }
            found += 1
            for key in ["x", "y"] {
                XCTAssertEqual(body.asRecord?[key]?.asDouble?.isFinite, true, file: file, line: line)
            }
        }
        XCTAssertEqual(found, usage.bodies, file: file, line: line)
    }
}

extension LoomView {
    func drawn(_ name: String) throws -> CGRect {
        let item = try XCTUnwrap(rustPage?.layers(id: name).first)
        XCTAssertNotNil(item.superlayer)
        return item.convert(item.bounds, to: layer)
    }

    func unposed(_ name: String) throws -> CGRect {
        var reader = try XCTUnwrap(runtime.handle?.observe([.string("bodyLayout"), .string(name)]))
        return try XCTUnwrap(reader.rect())
    }
}
