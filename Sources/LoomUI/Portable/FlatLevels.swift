import LoomGeometry

struct FlatLevels {
    private var layers: [(CGRect, Int)] = []
    private var lifted = 0

    static func overlaps(_ a: CGRect, _ b: CGRect) -> Bool {
        LoomTextFillTracker.intersects(LoomRect(a), LoomRect(b))
    }

    mutating func lift(_ r: CGRect) {
        lifted += 1
        layers.append((r, lifted))
    }

    mutating func level(of rect: @autoclosure () -> CGRect) -> Int {
        guard !layers.isEmpty else { return 0 }
        let frame = rect()
        var level = 0
        for (area, n) in layers where n > level && Self.overlaps(area, frame) { level = n }
        if level > 0 { layers.append((frame, level)) }
        return level
    }
}
