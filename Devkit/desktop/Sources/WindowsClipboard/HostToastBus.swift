#if os(Windows) && LOOM_PLATFORM_SERVICES
import CLoomHost
import Foundation
import PlatformServices
import PlatformWindows

public enum HostToastError: Error {
    case refused
    case unavailable
}

public final class HostToastBus: WindowsToastBus {
    private static let lock = NSLock()
    private static let listing = NSLock()
    private static var connected: HostToastBus?
    private static var listed: Set<String> = []

    private let lock = NSLock()
    private var lastID = 0
    private var handlers: [Int: (String, String?) -> Void] = [:]

    private init() {}

    public static func connect(app: String, name: String, icon: String? = nil) -> HostToastBus? {
        lock.withLock {
            if let connected { return connected }
            guard loom_toasts_connect(app, name, icon ?? "", WindowsToast.inputIdentifier, { arguments, typed in
                HostToastBus.current?.activated(String(cString: arguments), String(cString: typed))
            }) else { return nil }
            connected = HostToastBus()
            return connected
        }
    }

    private static var current: HostToastBus? { lock.withLock { connected } }

    public var setting: WindowsToastSetting {
        switch loom_toasts_setting() {
        case 1: return .enabled
        case 2: return .disabled
        default: return .unavailable
        }
    }

    public var isUnrestricted: Bool { loom_toasts_unrestricted() }

    public func observe(_ activated: @escaping (_ arguments: String, _ input: String?) -> Void) -> PlatformObservation {
        let id = lock.withLock {
            lastID += 1
            handlers[lastID] = activated
            return lastID
        }
        return PlatformBlockObservation { [weak self] in self?.lock.withLock { self?.handlers[id] = nil } }
    }

    public func show(_ toast: WindowsToast) throws {
        guard loom_toasts_show(toast.xml, toast.tag, toast.group) else { throw HostToastError.refused }
    }

    public func shownTags(in group: String) throws -> Set<String> {
        try Self.listing.withLock {
            Self.listed = []
            guard loom_toasts_list(group, { tag in HostToastBus.listed.insert(String(cString: tag)) }) else { throw HostToastError.unavailable }
            return Self.listed
        }
    }

    public func remove(tag: String, group: String) { loom_toasts_remove(tag, group) }

    public func removeAll() { loom_toasts_clear() }

    private func activated(_ arguments: String, _ typed: String) {
        for handler in lock.withLock({ Array(handlers.values) }) { handler(arguments, typed) }
    }
}
#endif
