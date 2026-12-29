import CLoomBridge
import Foundation
import LoomBridge
import LoomCore
import LoomSIMD
import LoomUI

public struct P2LetterTransform: Equatable {
    public var dx: CGFloat
    public var dy: CGFloat
    public var cos: CGFloat
    public var sin: CGFloat

    public init(dx: CGFloat, dy: CGFloat, cos: CGFloat, sin: CGFloat) {
        self.dx = dx
        self.dy = dy
        self.cos = cos
        self.sin = sin
    }
}

public protocol LoomPhysicsLetters: AnyObject {
    var frames: [CGRect] { get }
    var isActive: Bool { get }
    func setTransform(_ index: Int, _ transform: P2LetterTransform)
    func end()
}

struct PortableLetterHost {
    unowned let element: Element
    var origin: CGPoint
}

struct PortableLetterSet {
    unowned let element: Element
    let letters: LoomPhysicsLetters
    var ids: [Int32]
    let origin: CGPoint
    let group: LoomBridgeObject
    var poses: [LoomLetterPose]
}

extension LoomPhysicsSimulation {
    public var activePortableLetterSets: Int { portableLetterSets.count }

    public var portableLetterBodies: Int { portableLetterSets.reduce(0) { $0 + $1.ids.count } }

    public var portableParticleCount: Int { particles?.count ?? 0 }

    func emitParticles(_ n: Int, colors: [UInt32] = [], start: LoomConfettiEmission) {
        guard let host, canEmitParticles() else { return }
        if host.effectBudget != nil, !admitRun() { return }
        let limit = Loom2D.particleLimit(trust: host.trust, budget: host.effectBudget)
        guard limit > 0 else { return }
        var room = n
        if host.effectBudget != nil {
            let used = worlds.reduce(0) { $0 + ($1.particles?.count ?? 0) }
            room = min(n, max(0, limit - used))
        }
        guard room > 0 else { return }
        let p = particles ?? P2Particles(limit: limit)
        p.emit(room, colors: colors, start: start, seed: &rng)
        stats.particles = p.count
        guard p.count > 0 else {
            particles = nil
            return
        }
        particles = p
        didEmitParticles(p)
        startIfNeeded()
    }

    func stepParticles(_ dt: Float) {
        guard let particles else { return }
        particles.step(dt, gravity: config.gravity, floor: config.bounds ? Float(containerSize.height) : nil)
        stats.particles = particles.count
        didStepParticles(particles)
        if particles.count == 0 { self.particles = nil }
    }

    func releaseParticles() {
        let had = (particles?.count ?? 0) > 0
        particles?.clear()
        particles = nil
        stats.particles = 0
        didReleaseParticles(hadParticles: had)
    }

    func performConfetti(_ name: String, _ args: [Value]) -> Bool {
        guard let host else { return false }
        switch name {
        case "p2d.burst":
            guard let x = P2Confetti.point(args, at: 0), let y = P2Confetti.point(args, at: 1) else { return true }
            let n = P2Confetti.count(args, at: 2, fallback: P2Confetti.burstCount)
            let power = P2Confetti.burstPower(args)
            let colors = P2Confetti.palette(args.count > 4 ? args[4] : .null, theme: host.physicsTheme)
            emitParticles(n, colors: colors, start: .init(x: x, y: y, power: power, burst: 1))
        case "p2d.confetti":
            let n = P2Confetti.count(args, at: 0, fallback: P2Confetti.confettiCount)
            emitParticles(n, start: .init(x: Float(containerSize.width), y: 0, power: 0, burst: 0))
        default:
            return false
        }
        return true
    }

    func portableLetterSet(_ id: String) -> Int? {
        if let k = portableLetterSets.firstIndex(where: { $0.element.style.id == id }) { return k }
        guard let host, let letterHost = portableLetterHosts.values.first(where: { $0.element.style.id == id }) else { return nil }
        let e = letterHost.element
        guard case let .record(r) = e.style.body, let letters = host.beginPhysicsLetters(e) else { return nil }
        let origin = letterHost.origin
        let placement = LoomLetterPlacement(x: origin.x, y: origin.y, clock: clock, used: bodies.count + portableLetterBodies,
                                            limit: config.maxBodies, scale: config.scale)
        let frames = letters.frames
        guard !frames.isEmpty, frames.count <= config.maxBodies,
              let (handle, ids) = world.beginLetters(placement, frames, LoomRustPacket(.record(r)).bytes) else {
            letters.end()
            return nil
        }
        portableLetterSets.append(PortableLetterSet(element: e, letters: letters, ids: ids, origin: origin, group: handle,
                                                     poses: Array(repeating: LoomLetterPose(), count: frames.count)))
        return portableLetterSets.count - 1
    }

    func syncPortableLetters() {
        var k = portableLetterSets.count - 1
        while k >= 0 {
            let set = portableLetterSets[k]
            if !set.letters.isActive || portableLetterHosts[ObjectIdentifier(set.element)]?.origin != set.origin {
                endPortableLetters(at: k)
            }
            k -= 1
        }
    }

    func stepPortableLetters(alpha: Float) -> Int {
        var awake = 0
        for k in portableLetterSets.indices.reversed() {
            let letters = portableLetterSets[k].letters
            guard letters.isActive, world.stepLetters(&portableLetterSets[k], alpha, clock) else {
                endPortableLetters(at: k)
                continue
            }
            let poses = portableLetterSets[k].poses
            for (i, p) in poses.enumerated() {
                letters.setTransform(i, P2LetterTransform(dx: p.dx, dy: p.dy, cos: p.cosine, sin: p.sine))
            }
            awake += poses.count
        }
        if awake > 0 { host?.physicsPictureChanged() }
        return awake
    }

    func wakePortableLetters() {
        for set in portableLetterSets {
            for id in set.ids { world.wake(id) }
        }
    }

    func endPortableLetters(at k: Int) {
        let set = portableLetterSets.remove(at: k)
        for id in set.ids { world.destroyBody(id) }
        set.letters.end()
        host?.physicsPictureChanged()
    }

    func endAllPortableLetters() {
        while !portableLetterSets.isEmpty { endPortableLetters(at: portableLetterSets.count - 1) }
    }
}
