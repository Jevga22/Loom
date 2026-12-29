public enum LoomGameValues {
    public static func layerBits(_ v: Value?, names: inout [String], limit: Int) -> UInt32? {
        guard let v else { return nil }
        if let n = v.asDouble, n.isFinite { return UInt32(clamping: Int64(min(max(n, 0), Double(UInt32.max)))) }
        let wanted: [String]
        if let s = v.asString { wanted = [s] } else if let l = v.asList { wanted = l.prefix(64).compactMap { $0.asString } } else { return nil }
        var out: UInt32 = 0
        for n in wanted {
            if let i = names.firstIndex(of: n) {
                out |= 1 << UInt32(i)
            } else if names.count < limit {
                names.append(n)
                out |= 1 << UInt32(names.count - 1)
            }
        }
        return out
    }
}
