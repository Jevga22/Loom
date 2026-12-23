import Foundation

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
    public var containers: Int
    public var continuous: LoomContinuousBudget?

    public init(bodies: Int, joints: Int, particles: Int, runSeconds: Double, framesPerSecond: Double, frameMilliseconds: Double,
                slowFramesToStop: Int, stepsPerFrame: Int, stepHz: Double, emitters: Int, emitterSeconds: Double,
                emitterLifetime: Double, emitterParticles: Float, containers: Int = 4, continuous: LoomContinuousBudget? = nil) {
        self.bodies = bodies
        self.joints = joints
        self.particles = particles
        self.runSeconds = runSeconds
        self.framesPerSecond = framesPerSecond
        self.frameMilliseconds = frameMilliseconds
        self.slowFramesToStop = slowFramesToStop
        self.stepsPerFrame = stepsPerFrame
        self.stepHz = stepHz
        self.emitters = emitters
        self.emitterSeconds = emitterSeconds
        self.emitterLifetime = emitterLifetime
        self.emitterParticles = emitterParticles
        self.containers = containers
        self.continuous = continuous
    }

    public static let plugin = LoomEffectBudget(bodies: 300, joints: 100, particles: 300, runSeconds: 2, framesPerSecond: 60,
                                                frameMilliseconds: 4, slowFramesToStop: 8, stepsPerFrame: 4, stepHz: 120,
                                                emitters: 4, emitterSeconds: 0.5, emitterLifetime: 2, emitterParticles: 300)

    public static let pluginGame: LoomEffectBudget = {
        var budget = LoomEffectBudget.plugin
        budget.continuous = .plugin
        budget.bodies = LoomContinuousBudget.plugin.bodies
        return budget
    }()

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

    public init(movingBodies: Int, staticBodies: Int, framesPerSecond: Double, stepHz: Double, stepsPerFrame: Int,
                cpuMillisecondsPerSecond: Double, overBudgetSecondsToPause: Int, idleSeconds: Double,
                sprites: Int, spritePixels: Int, spriteFrames: Int) {
        self.movingBodies = movingBodies
        self.staticBodies = staticBodies
        self.framesPerSecond = framesPerSecond
        self.stepHz = stepHz
        self.stepsPerFrame = stepsPerFrame
        self.cpuMillisecondsPerSecond = cpuMillisecondsPerSecond
        self.overBudgetSecondsToPause = overBudgetSecondsToPause
        self.idleSeconds = idleSeconds
        self.sprites = sprites
        self.spritePixels = spritePixels
        self.spriteFrames = spriteFrames
    }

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
