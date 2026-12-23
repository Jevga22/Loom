import Foundation

public struct StrokeSpring: Equatable, Sendable {
    public enum Regime: String, Equatable, Sendable {
        case underdamped
        case critical
        case overdamped
    }

    public struct Sample: Equatable, Sendable {
        public let position: Double
        public let velocity: Double

        public init(position: Double, velocity: Double) {
            self.position = position
            self.velocity = velocity
        }
    }

    public let mass: Double
    public let stiffness: Double
    public let damping: Double
    public let initialDisplacement: Double
    public let initialVelocity: Double

    public let naturalFrequency: Double
    public let dampingRatio: Double
    public let regime: Regime

    private let decayRate: Double

    public init?(
        mass: Double,
        stiffness: Double,
        damping: Double,
        displacement: Double,
        initialVelocity: Double
    ) {
        guard
            mass.isFinite, mass > 0,
            stiffness.isFinite, stiffness > 0,
            damping.isFinite, damping >= 0,
            displacement.isFinite,
            initialVelocity.isFinite
        else {
            return nil
        }

        let omega0 = (stiffness / mass).squareRoot()
        let gamma = damping / (2 * mass)
        guard omega0.isFinite, omega0 > 0, gamma.isFinite, gamma >= 0 else {
            return nil
        }

        let zeta = gamma / omega0
        guard zeta.isFinite, zeta >= 0 else {
            return nil
        }

        self.mass = mass
        self.stiffness = stiffness
        self.damping = damping
        self.initialDisplacement = displacement
        self.initialVelocity = initialVelocity
        self.naturalFrequency = omega0
        self.dampingRatio = zeta
        self.decayRate = gamma

        if abs(zeta - 1) <= 1e-9 {
            self.regime = .critical
        } else if zeta < 1 {
            self.regime = .underdamped
        } else {
            self.regime = .overdamped
        }
    }

    public func sample(at elapsedSeconds: Double) -> Sample? {
        guard elapsedSeconds.isFinite, elapsedSeconds >= 0 else {
            return nil
        }

        let t = elapsedSeconds
        let x0 = initialDisplacement
        let v0 = initialVelocity
        let gamma = decayRate
        let omega0Sq = stiffness / mass

        if t == 0 {
            return Sample(position: x0, velocity: v0)
        }

        let envelope = exp(-gamma * t)
        let accelCoeff = gamma * v0 + omega0Sq * x0
        let disc = omega0Sq - gamma * gamma
        let s = disc * t * t

        let position: Double
        let velocity: Double

        if abs(s) <= 1e-4 {
            let s2 = s * s
            let s3 = s2 * s
            let cTerm = 1 - s / 2 + s2 / 24 - s3 / 720
            let sTerm = 1 - s / 6 + s2 / 120 - s3 / 5040
            let velCoeff = v0 + gamma * x0
            position = envelope * (x0 * cTerm + velCoeff * t * sTerm)
            velocity = envelope * (v0 * cTerm - accelCoeff * t * sTerm)
        } else if disc > 0 {
            let omegaD = disc.squareRoot()
            let phase = omegaD * t
            let cosP = cos(phase)
            let sinOverOmegaD = sin(phase) / omegaD
            let velCoeff = v0 + gamma * x0
            position = envelope * (x0 * cosP + velCoeff * sinOverOmegaD)
            velocity = envelope * (v0 * cosP - accelCoeff * sinOverOmegaD)
        } else {
            let alpha = (-disc).squareRoot()
            let r2 = -(gamma + alpha)
            let r1 = -omega0Sq / (gamma + alpha)
            let twoAlpha = 2 * alpha
            let c1 = (v0 - r2 * x0) / twoAlpha
            let c2 = (r1 * x0 - v0) / twoAlpha
            let e1 = exp(r1 * t)
            let e2 = exp(r2 * t)
            position = c1 * e1 + c2 * e2
            velocity = c1 * r1 * e1 + c2 * r2 * e2
        }

        guard position.isFinite, velocity.isFinite else {
            return nil
        }

        return Sample(position: position, velocity: velocity)
    }
}
