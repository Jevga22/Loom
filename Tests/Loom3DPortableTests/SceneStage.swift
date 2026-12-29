import Foundation
@testable import Loom3D
import LoomCompiler
@testable import LoomCore
import LoomSIMD
import XCTest

final class SceneStage {
    let runtime: LoomTestPage
    let scene = Scene3DModel()
    let game = Scene3DGame()
    private(set) var physics: ScenePhysics?
    private let trust: LoomTrust

    init(_ source: String, trust: LoomTrust = .app) throws {
        self.trust = trust
        runtime = LoomTestPage(document: try LoomCompiler.compile(source), trust: trust)
        scene.trust = trust
        scene.limits = .forTrust(trust)
        try sync()
    }

    convenience init(nodes: String, states: String = "", trust: LoomTrust = .app) throws {
        try self.init("""
        \(states)
        Scene3D(camera: .perspective(position: [0, 8, 12], target: [0, 0, 0])) {
            \(nodes)
        }.frame(height: 300)
        """, trust: trust)
        finishMeshing()
    }

    private func container(_ element: Element) -> Element? {
        if element.style.scene3d != .null { return element }
        for child in element.children { if let found = container(child) { return found } }
        return nil
    }

    func sync() throws {
        _ = scene.sync(try XCTUnwrap(container(runtime.sceneRoot)))
        syncPhysics()
    }

    func set(_ name: String, _ value: Value) throws {
        runtime.set(name, value)
        try sync()
    }

    private func syncPhysics() {
        guard scene.bodiesChanged else { return }
        scene.bodiesChanged = false
        if physics == nil {
            guard scene.hasBodies, let config = container(runtime.root)?.style.scene3d.asRecord else { return }
            let made = ScenePhysics(trust: trust, gravity: Scene3DModel.vec(config["gravity"], F3(0, -9.81, 0)), handlers: ["arrive3d"])
            made.layerNames = (config["layers"]?.asList ?? []).compactMap(\.asString)
            made.setTiming(timeScale: config["timeScale"]?.asDouble ?? 1, tickHz: nil, ticking: false, cap: scene.limits.ticksPerSecond)
            physics = made
        }
        scene.update()
        physics?.sync(scene)
    }

    func step(_ dt: Double = 1 / 120) {
        if scene.hasTerrainWork {
            let ready = scene.prepareTerrainHeights()
            syncPhysics()
            guard ready else { return }
            scene.buildTerrainChunks()
        }
        scene.time += dt
        _ = physics?.advance(dt)
        scene.update(dt: Float(dt))
        if scene.batchesDirty { scene.rebuildBatches() }
        if let physics, physics.staticTweens > 0 { physics.placeStaticTweens() }
    }

    func run(_ seconds: Double, rate: Double = 120) {
        for _ in 0..<Int(seconds * rate) { step(1 / rate) }
    }

    func finishMeshing(file: StaticString = #filePath, line: UInt = #line) {
        let deadline = Date().addingTimeInterval(10)
        while scene.hasTerrainWork && Date() < deadline {
            step()
            if scene.hasTerrainWork { Thread.sleep(forTimeInterval: 0.001) }
        }
        XCTAssertFalse(scene.hasTerrainWork, file: file, line: line)
    }

    func node(_ id: String, file: StaticString = #filePath, line: UInt = #line) throws -> Node3D {
        try XCTUnwrap(scene.node(id), id, file: file, line: line)
    }

    func sculpt(_ id: String, x: Float, z: Float, radius: Float, by amount: Float) throws {
        _ = scene.sculpt(try node(id), x: x, z: z, radius: radius, amount: amount)
    }

    func body(_ id: String) throws -> F3 { try node(id).bodyPos }
}

extension LoomTestPage {
    var sceneRoot: Element {
        let tree = root!
        tree.forEachDescendant { $0.touched = true }
        return tree
    }

    func scene3D(_ width: CGFloat, _ height: CGFloat? = nil) throws -> Element {
        var found: Element?
        sceneRoot.forEachInSubtree { if $0.kind == .scene3D { found = $0 } }
        let scene = try XCTUnwrap(found)
        scene.frame = CGRect(x: 0, y: 0, width: width, height: height ?? width)
        return scene
    }
}

extension SceneDriver3D {
    func pixel(_ x: Int, _ y: Int) -> SIMD4<UInt8> {
        let at = (y * width + x) * 4
        return SIMD4(pixels[at], pixels[at + 1], pixels[at + 2], pixels[at + 3])
    }
}
