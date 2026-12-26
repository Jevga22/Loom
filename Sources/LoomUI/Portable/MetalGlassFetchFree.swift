import Foundation

enum MetalGlassFetchFree {
    static let fragments: Set<String> = ["gc_vibrant_frag", "gc_displace_native_frag", "gc_mix_frag", "gc_lift_frag", "gc_most_frag", "gc_group_frag"]
    private static let merged = ["tint_frag_merged", "tint_frag_sdf_merged", "rim_frag_merged", "rim_frag_sdf_merged", "loom_glass_diff_frag_merged", "loom_glass_diff_keep_frag_merged"]

    static func replacement(for fragment: String) -> String? {
        fragments.contains(fragment) ? fragment + "_tex" : nil
    }

    static func program(_ program: String) -> String {
        var out = program
        for name in fragments.union(merged) {
            guard let start = ["float4", "half4", "GlassChanges"].lazy.compactMap({ out.range(of: "fragment \($0) \(name)(") }).first else { continue }
            var depth = 0
            var opened = false
            var end = start.lowerBound
            for i in out[start.lowerBound...].indices {
                let c = out[i]
                if c == "{" {
                    depth += 1
                    opened = true
                } else if c == "}" {
                    depth -= 1
                    if opened && depth == 0 {
                        end = out.index(after: i)
                        break
                    }
                }
            }
            if end > start.lowerBound { out.removeSubrange(start.lowerBound..<end) }
        }
        return out
    }
}
