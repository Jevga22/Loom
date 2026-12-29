import CLoomBridge

package enum LoomResidualCurve {
    package static func spring(mass m: Double, stiffness k: Double, damping c: Double, velocity v0: Double, at t: Double) -> Double {
        loom_clock_residual(m, k, c, v0, t)
    }
}
