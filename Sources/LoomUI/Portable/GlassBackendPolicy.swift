import Foundation

public enum LoomGlassBackend: String, CaseIterable {
    case metal
    case gpui
}

struct LoomGlassBackendPolicy {
    private(set) var requested: LoomGlassBackend
    let isRequestedByEnvironment: Bool
    let bundlePath: String?

    init(environment: [String: String]) {
        let named = environment["TG_LOOM_GLASS_BACKEND"].flatMap(LoomGlassBackend.init)
        requested = named ?? .metal
        isRequestedByEnvironment = named != nil
        bundlePath = environment["LOOM_GPUI_BUNDLE"].flatMap { $0.hasPrefix("/") ? $0 : nil }
    }

    mutating func select(_ backend: LoomGlassBackend) -> Bool {
        guard requested != backend else { return false }
        requested = backend
        return true
    }

    func active(hasGPUI: @autoclosure () -> Bool) -> LoomGlassBackend {
        requested == .gpui && hasGPUI() ? .gpui : .metal
    }
}

struct LoomGlassDrawStats {
    private(set) var draws = 0
    private(set) var misses = 0
    private var reported = Set<String>()

    mutating func drew() { draws += 1 }

    mutating func missed(_ reason: String) -> Bool {
        misses += 1
        return reported.insert(reason).inserted
    }
}
