import XCTest
@testable import Loom2D
import LoomCompiler
import LoomCore
import LoomUI

struct P2FuzzRandom: RandomNumberGenerator {
    var state: UInt64

    init(_ seed: UInt64) { state = seed &* 0x9E37_79B9_7F4A_7C15 &+ 0x2545_F491_4F6C_DD1D }

    mutating func next() -> UInt64 {
        state &+= 0x9E37_79B9_7F4A_7C15
        var z = state
        z = (z ^ (z >> 30)) &* 0xBF58_476D_1CE4_E5B9
        z = (z ^ (z >> 27)) &* 0x94D0_49BB_1331_11EB
        return z ^ (z >> 31)
    }

    mutating func int(_ range: ClosedRange<Int>) -> Int {
        let span = UInt64(range.upperBound - range.lowerBound) + 1
        return range.lowerBound + Int(next() % span)
    }

    mutating func chance(_ percent: Int) -> Bool { int(0...99) < percent }

    static let doubles: [Double] = [0, -0.0, 1, -1, 0.5, 1e-300, 1e6, -1e6, 1e9, 1e12, 1e18, 9.3e18, -9.3e18, 1e300, -1e300,
                                    .greatestFiniteMagnitude, -.greatestFiniteMagnitude, .infinity, -.infinity, .nan]

    mutating func double() -> Double {
        if chance(60) { return Double(next() % 1_000_001) / 1000 - 500 }
        return P2FuzzRandom.doubles[int(0...(P2FuzzRandom.doubles.count - 1))]
    }

    mutating func value(names: [String]) -> Value {
        switch int(0...9) {
        case 0...4: return .double(double())
        case 5: return .int(Int(truncatingIfNeeded: next()))
        case 6: return .string(names.isEmpty || chance(20) ? "missing" : names[int(0...(names.count - 1))])
        case 7: return .list((0..<int(0...4)).map { _ in .double(double()) })
        case 8: return .bool(chance(50))
        default: return .null
        }
    }
}

final class Physics2DAdmissionFuzzTests: Loom2DTestCase {
    static let document = """
    import p2d
    state x = 100.0
    state y = 50.0
    state w = 40.0
    state h = 30.0
    state spin = 0.0
    state items = [0, 1, 2]
    state shown = true
    Physics(gravity: [0, 900]) {
        Rect().frame(width: 400, height: 20).offset(x: 0, y: 560).body(.static).id("floor")
        if shown {
            for item, i in items key i {
                Rect().frame(width: w, height: h).offset(x: x + item * 10, y: y).body(.dynamic, spin: spin).id("box\\(i)")
            }
        }
        Circle().frame(width: 30, height: 30).offset(x: 200, y: 100).body(.dynamic).id("ball")
    }.frame(width: 400, height: 600)
    """

    func arguments(_ r: inout P2FuzzRandom, _ names: [String]) -> [Value] {
        (0..<r.int(0...6)).map { i -> Value in
            if i == 0 && r.chance(70) { return .string(names[r.int(0...(names.count - 1))]) }
            return r.chance(70) ? .double(r.double()) : r.value(names: names)
        }
    }

    func testDocumentUpdatesAndCommandsWithExtremeValues() throws {
        let doc = try LoomCompiler.compile(Self.document)
        var r = P2FuzzRandom(2026)
        var cases = 0
        let names = ["floor", "ball", "box0", "box1", "box2", "box7"]
        let commands = ["p2d.body", "p2d.boxCast", "p2d.burst", "p2d.camera", "p2d.cameraShake", "p2d.confetti", "p2d.controller", "p2d.force",
                        "p2d.glide", "p2d.gravity", "p2d.input", "p2d.jump", "p2d.keys", "p2d.motor", "p2d.objects", "p2d.path", "p2d.place",
                        "p2d.play", "p2d.pointQuery", "p2d.positions", "p2d.push", "p2d.raycast", "p2d.regionQuery", "p2d.reset", "p2d.setTile",
                        "p2d.shake", "p2d.shapeCast", "p2d.spin", "p2d.tile", "p2d.time", "p2d.torque", "p2d.toss", "p2d.velocity", "p2d.wake", "p2d.angle"]
        for round in 0..<40 {
            let trust: LoomTrust = [.untrusted, .user, .app][round % 3]
            let v = LoomView(document: doc, frame: NSRect(x: 0, y: 0, width: 400, height: 600), trust: trust)
            v.updateNow()
            let p = try XCTUnwrap(v.plugin(LoomPhysicsPlugin.self))
            for _ in 0..<150 {
                cases += 1
                switch r.int(0...5) {
                case 0:
                    let key = ["x", "y", "w", "h", "spin"][r.int(0...4)]
                    v.runtime.set(key, .double(r.double()))
                    v.updateNow()
                case 1:
                    v.runtime.set("items", .list((0..<(r.chance(90) ? r.int(0...6) : r.int(0...300))).map { _ in .double(r.double()) }))
                    v.runtime.set("shown", .bool(r.chance(80)))
                    v.updateNow()
                case 2, 3:
                    p.perform(commands[r.int(0...(commands.count - 1))], arguments(&r, names))
                case 4:
                    _ = p.query(commands[r.int(0...(commands.count - 1))], arguments(&r, names))
                default:
                    p.tick(r.chance(90) ? 1 / 60 : r.double())
                }
            }
        }
        XCTAssertGreaterThanOrEqual(cases, 6000)
    }
}
