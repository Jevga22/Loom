import CLoomBridge
import Foundation
import LoomCore

struct FlatLevels {
    private var layers: [LoomFlatLevelEntry] = []

    static func overlaps(_ a: CGRect, _ b: CGRect) -> Bool {
        loom_flat_overlaps(.init(a), .init(b))
    }

    mutating func lift(_ r: CGRect) {
        layers.append(LoomFlatLevelEntry(frame: .init(r), level: 0))
    }

    mutating func level(of rect: @autoclosure () -> CGRect) -> Int {
        guard !layers.isEmpty else { return 0 }
        let frame = LoomControlRect(rect())
        let level = loom_flat_level(layers, layers.count, frame)
        if level > 0 { layers.append(LoomFlatLevelEntry(frame: frame, level: level)) }
        return level
    }
}
