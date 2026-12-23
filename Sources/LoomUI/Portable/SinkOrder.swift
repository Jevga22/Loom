enum LoomSinkOrder {
    static func prefix(of id: String) -> String {
        guard let cut = id.lastIndex(where: { $0 == "_" || $0 == "-" }) else { return id }
        return String(id[..<cut])
    }

    static func target(from current: Int, prefix: String, ownerID: (Int) -> String?) -> Int? {
        (0..<current).first { index in
            guard let id = ownerID(index) else { return false }
            return prefix.isEmpty || id.hasPrefix(prefix)
        }
    }
}
