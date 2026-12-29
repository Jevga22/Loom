import CLoomBridge
import Foundation
import LoomCore

enum LoomShaderChainPlan {
    static func draws(_ passes: [LoomShaderPass], width: Int, height: Int, size: CGSize, scale: CGFloat) -> [LoomShaderChainDraw] {
        guard !passes.isEmpty else { return [] }
        let input = passes.map { pass in
            let within = pass.within ?? .zero
            let flags = (pass.name != nil ? LOOM_SHADER_CHAIN_SHADER : 0) | (pass.extendsEdges ? LOOM_SHADER_CHAIN_EXTENDS : 0)
                | (pass.linearLight ? LOOM_SHADER_CHAIN_LINEAR : 0) | (pass.within != nil ? LOOM_SHADER_CHAIN_WITHIN : 0)
            return LoomShaderChainPass(scale: (pass.scale, pass.scaleY), radius: (pass.radius, pass.radiusY),
                                       within: (within.x, within.y, within.z, within.w), flags: flags)
        }
        var draws = [LoomShaderChainDraw](repeating: .init(), count: input.count * 4 + 1)
        var count = loom_shader_chain_plan(input, input.count, width, height, Double(size.width), Double(size.height), Double(scale), &draws, draws.count)
        if count > draws.count {
            draws = .init(repeating: .init(), count: count)
            count = loom_shader_chain_plan(input, input.count, width, height, Double(size.width), Double(size.height), Double(scale), &draws, draws.count)
        }
        return Array(draws.prefix(count))
    }

    static func uniform(_ draw: LoomShaderChainDraw) -> [Float]? {
        var out = [Float](repeating: 0, count: Int(LOOM_SHADER_CHAIN_UNIFORM))
        return loom_shader_chain_uniform([draw], &out, out.count) == LOOM_BRIDGE_DONE ? out : nil
    }

    static func normalizedWithin(_ rect: SIMD4<Float>?, size: CGSize) -> SIMD4<Float>? {
        guard let rect else { return nil }
        var out = [Float](repeating: 0, count: 4)
        let done = loom_shader_chain_within([rect.x, rect.y, rect.z, rect.w], 4, Double(size.width), Double(size.height), &out, out.count)
        return done == LOOM_BRIDGE_DONE ? SIMD4(out) : nil
    }
}
