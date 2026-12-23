import Foundation

public enum LoomInputEventsPolicy {
    private static let kinds: [Int: Int] = [
        1: 0, 6: 1, 2: 2, 3: 3, 7: 4, 4: 5, 25: 6, 27: 7, 26: 8,
        5: 9, 8: 10, 9: 11, 22: 12, 30: 13, 32: 14, 18: 15, 31: 16,
        10: 17, 11: 18, 12: 19
    ]

    public static func kindCode(rawValue: Int) -> Int {
        kinds[rawValue] ?? 20
    }

    public static func eventTypes(for kindCodes: Set<Int>) -> [Int] {
        kinds.compactMap { kindCodes.contains($0.value) ? $0.key : nil }
    }

    public static func rawScrollDelta(axis2: Int64?, axis1: Int64?, count: Int64?, fallbackX: Double, fallbackY: Double) -> (x: Double, y: Double, count: Int) {
        guard let axis2, let axis1, let count else { return (fallbackX, fallbackY, 0) }
        return (Double(axis2), Double(axis1), Int(count))
    }

    public static func restoresMouseMovedEvents(wasDisabled: Bool) -> Bool {
        wasDisabled
    }

    public static func losesCapture(windowResignedKey: Bool, sheetWillBegin: Bool, windowWillClose: Bool, windowMiniaturized: Bool, windowVisible: Bool, applicationResigned: Bool, applicationWillTerminate: Bool) -> Bool {
        windowResignedKey || sheetWillBegin || windowWillClose || windowMiniaturized || !windowVisible || applicationResigned || applicationWillTerminate
    }
}
