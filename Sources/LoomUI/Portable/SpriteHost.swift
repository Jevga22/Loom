import CLoomBridge
import Foundation
import LoomCore

protocol SpriteEmitter: AnyObject {
    var particleBirthRate: CGFloat { get set }
    var particleLifetime: CGFloat { get }
    var numParticlesToEmit: Int { get set }
    func resetSimulation()
}

struct LoomSpriteFieldPlan {
    enum Kind: String {
        case vortex, noise, turbulence, radialGravity, drag, gravity
    }

    let kind: Kind
    let strength: Float
}

struct SpriteScene {
    fileprivate var look: [Value] = []
    fileprivate var origin = CGPoint(x: 0.5, y: 0.5)
    fileprivate var rate: CGFloat = 0
    fileprivate var playing = true
}

protocol SpriteHost: AnyObject {
    associatedtype Emitter: SpriteEmitter
    init(frame: CGRect)
    var frame: CGRect { get set }
    var bounds: CGRect { get }
    var isHidden: Bool { get }
    var isPaused: Bool { get set }
    var sprite: SpriteScene { get set }
    var emitterNode: Emitter? { get }
    func present(_ emitter: Emitter?, field: LoomSpriteFieldPlan?)
    func place(at point: CGPoint)
    func removeFromSuperview()
}

extension SpriteHost {
    func refreshPause(visible: Bool) {
        let paused = !visible || isHidden || bounds.isEmpty
        if isPaused != paused { isPaused = paused }
    }

    func place() {
        place(at: CGPoint(x: bounds.width * sprite.origin.x, y: bounds.height * (1 - sprite.origin.y)))
    }

    func configure(_ options: Value, image: String, limit: Float, load: (String) -> Emitter?) {
        func field(_ key: String) -> Value? { LoomSurfaceValues.field(options, key) }
        var fields = LoomRecord()
        if case let .record(given) = options { fields = given }
        for placement in ["playing", "x", "y", "width", "height"] { fields[placement] = nil }
        let look: [Value] = [.record(fields), .string(image)]
        let archive = image.hasSuffix(".sks")
        if sprite.look != look {
            sprite = SpriteScene(look: look)
            let emitter = archive ? load(image) : nil
            var plan: LoomSpriteFieldPlan?
            if let emitter {
                let config = loom_sprite_emitter(Double(emitter.particleBirthRate), Double(emitter.particleLifetime), emitter.numParticlesToEmit,
                                                 Int(limit), field("strength")?.asDouble ?? 1)
                emitter.particleBirthRate = CGFloat(config.rate)
                emitter.numParticlesToEmit = config.count
                sprite.rate = emitter.particleBirthRate
                if let name = field("field")?.text, let kind = LoomSpriteFieldPlan.Kind(rawValue: name) {
                    plan = LoomSpriteFieldPlan(kind: kind, strength: config.strength)
                }
            }
            present(emitter, field: plan)
        }
        sprite.origin = CGPoint(x: field("x")?.asCoordinate ?? 0.5, y: field("y")?.asCoordinate ?? 0.5)
        place()
        guard let emitter = emitterNode else { return }
        let next = field("playing")?.isTruthy ?? true
        let change = loom_sprite_change(sprite.playing, next, emitter.numParticlesToEmit, field("count")?.asDouble ?? 0, archive, Double(sprite.rate))
        guard change.changed else { return }
        sprite.playing = next
        if change.reset { emitter.resetSimulation() }
        emitter.particleBirthRate = CGFloat(change.rate)
    }

    static func sync(_ sprites: [ObjectIdentifier: Element], in views: inout [ObjectIdentifier: Self],
                     frame: (Element) -> CGRect?, attach: (Self) -> Void, configure: (Self, Element) -> Void) {
        var live = Set<ObjectIdentifier>()
        for (id, element) in sprites {
            guard !element.style.hidden, let rect = frame(element) else { continue }
            live.insert(id)
            let view: Self
            if let existing = views[id] {
                view = existing
            } else {
                view = Self(frame: rect)
                views[id] = view
                attach(view)
            }
            if view.frame != rect { view.frame = rect }
            configure(view, element)
        }
        for (id, view) in views where !live.contains(id) {
            view.present(nil, field: nil)
            view.removeFromSuperview()
            views[id] = nil
        }
    }
}
