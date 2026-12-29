import CLoomBridge
import Foundation
import LoomBridge
import LoomCore

public struct LoomEffectBudget: Equatable {
    public var bodies: Int
    public var joints: Int
    public var particles: Int
    public var runSeconds: Double
    public var framesPerSecond: Double
    public var frameMilliseconds: Double
    public var slowFramesToStop: Int
    public var stepsPerFrame: Int
    public var stepHz: Double
    public var emitters: Int
    public var emitterSeconds: Double
    public var emitterLifetime: Double
    public var emitterParticles: Float
    public var containers: Int = 4
    public var continuous: LoomContinuousBudget?

    public static let plugin = LoomEffectBudget(bodies: 300, joints: 100, particles: 300, runSeconds: 2, framesPerSecond: 60,
                                                frameMilliseconds: 4, slowFramesToStop: 8, stepsPerFrame: 4, stepHz: 120,
                                                emitters: 4, emitterSeconds: 0.5, emitterLifetime: 2, emitterParticles: 300)

    public static let pluginGame: LoomEffectBudget = {
        var budget = LoomEffectBudget.plugin
        budget.continuous = .plugin
        budget.bodies = LoomContinuousBudget.plugin.bodies
        return budget
    }()

    #if DEBUG
    package static let unoptimizedSlowdown: Double = 16
    #else
    package static let unoptimizedSlowdown: Double = 1
    #endif

    package var physicsLimits: LoomPhysicsBudget {
        let game = continuous ?? .plugin
        return LoomPhysicsBudget(bodies: bodies, joints: joints, particles: particles, containers: containers,
                                 seconds: runSeconds, fps: framesPerSecond, milliseconds: frameMilliseconds * Self.unoptimizedSlowdown,
                                 slowFrames: slowFramesToStop, steps: stepsPerFrame, hz: stepHz,
                                 moving: game.movingBodies, fixed: game.staticBodies, gameFPS: game.framesPerSecond,
                                 gameHz: game.stepHz, gameSteps: game.stepsPerFrame, cpu: game.cpuMillisecondsPerSecond * Self.unoptimizedSlowdown,
                                 overSeconds: game.overBudgetSecondsToPause, idle: game.idleSeconds,
                                 sprites: game.sprites, pixels: game.spritePixels, frames: game.spriteFrames, games: continuous != nil)
    }

    public var runFrames: Int { Int((runSeconds * framesPerSecond).rounded(.up)) + 2 }
    public var runSteps: Int { Int((runSeconds * stepHz).rounded(.up)) }
    public var runMilliseconds: Double { runSeconds * framesPerSecond * frameMilliseconds }
}

public struct LoomContinuousBudget: Equatable {
    public var movingBodies: Int
    public var staticBodies: Int
    public var framesPerSecond: Double
    public var stepHz: Double
    public var stepsPerFrame: Int
    public var cpuMillisecondsPerSecond: Double
    public var overBudgetSecondsToPause: Int
    public var idleSeconds: Double
    public var sprites: Int
    public var spritePixels: Int
    public var spriteFrames: Int

    public static let plugin = LoomContinuousBudget(movingBodies: 64, staticBodies: 256, framesPerSecond: 60, stepHz: 60, stepsPerFrame: 2,
                                                    cpuMillisecondsPerSecond: 40, overBudgetSecondsToPause: 3, idleSeconds: 60,
                                                    sprites: 64, spritePixels: 256 * 256, spriteFrames: 64)

    public var bodies: Int { movingBodies + staticBodies }
}

public struct LoomUserActionGate: Equatable {
    public let runsPerAction: Int
    public private(set) var seen: UInt64 = 0
    public private(set) var credits: Int
    public private(set) var granted = 0
    public private(set) var refused = 0

    public init(runsPerAction: Int) {
        self.runsPerAction = runsPerAction
        credits = runsPerAction
    }

    public func isFresh(_ actions: UInt64) -> Bool { actions != seen }

    public mutating func take(_ actions: UInt64) -> Bool {
        if actions != seen {
            seen = actions
            credits = runsPerAction
        }
        guard credits > 0 else {
            refused += 1
            return false
        }
        credits -= 1
        granted += 1
        return true
    }
}

extension LoomRustSession {
    @discardableResult
    package func setPhysicsBudget(_ budget: LoomEffectBudget?, focused: Bool, visible: Bool) -> Bool {
        guard let handle else { return false }
        let input = LoomPhysicsBudgetInput(actions: userActions, focused: focused, visible: visible)
        return handle.use { loom_page_physics_budget($0, budget != nil, budget?.physicsLimits ?? .init(), input) }
    }
}
