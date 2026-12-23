#if os(Windows) && LOOM_PLATFORM_SERVICES
import CLoomHost
import Foundation
import PlatformServices
import PlatformWindows

final class HostShell: WindowsBrowserShell {
    private struct Recycling {
        let paths: [String]
        let completion: (Result<[String: String], Error>) -> Void
        var moved: [String] = []
    }

    private static let lock = NSLock()
    private static var lastID: UInt32 = 0
    private static var recycling: [UInt32: Recycling] = [:]
    private static var program: String?

    func openURI(_ uri: String) -> Bool { loom_workspace_visit(uri, "") }

    func openFile(_ path: String) -> Bool { !path.hasPrefix(#"\\"#) && loom_workspace_open(path) }

    func openBrowserItem(_ uri: String, progID: String) { _ = loom_workspace_visit(uri, progID) }

    func revealItems(_ paths: [String], inFolder folder: String) -> Bool { loom_workspace_reveal(folder, paths.joined(separator: "\n")) }

    func openFolder(_ folder: String) { _ = loom_workspace_reveal(folder, "") }

    func defaultProgID(forURLScheme scheme: String) -> String? {
        Self.lock.withLock {
            Self.program = nil
            loom_workspace_program(scheme) { HostShell.program = String(cString: $0) }
            return Self.program
        }
    }

    func recycle(_ paths: [String], completion: @escaping (Result<[String: String], Error>) -> Void) {
        let id = Self.lock.withLock { () -> UInt32 in
            Self.lastID &+= 1
            Self.recycling[Self.lastID] = Recycling(paths: paths, completion: completion)
            return Self.lastID
        }
        let started = loom_workspace_recycle(id, paths.joined(separator: "\n")) { HostShell.receive($0, $1, String(cString: $2)) }
        if !started { Self.receive(id, 2, "") }
    }

    private static func receive(_ id: UInt32, _ kind: UInt32, _ path: String) {
        if kind == 0 { return lock.withLock { recycling[id]?.moved.append(path) } }
        guard let done = lock.withLock({ recycling.removeValue(forKey: id) }) else { return }
        guard kind == 1 else { return done.completion(.failure(WindowsWorkspaceError.recycleFailed)) }
        done.completion(.success(Dictionary(zip(done.paths, done.moved), uniquingKeysWith: { first, _ in first })))
    }
}

final class HostSessionEvents: WindowsSessionBus {
    private static let lock = NSLock()
    private static var lastID = 0
    private static var handlers: [Int: (WindowsSessionSignal, @escaping () -> Void) -> Void] = [:]

    func observe(_ handler: @escaping (WindowsSessionSignal, @escaping () -> Void) -> Void) -> PlatformObservation {
        let id = Self.lock.withLock { () -> Int in
            Self.lastID += 1
            Self.handlers[Self.lastID] = handler
            return Self.lastID
        }
        loom_workspace_observe { HostSessionEvents.changed(sleeping: $0) }
        return PlatformBlockObservation { Self.lock.withLock { Self.handlers[id] = nil } }
    }

    static func changed(sleeping: Bool) {
        for handler in lock.withLock({ Array(handlers.values) }) { handler(sleeping ? .suspend : .resume, {}) }
    }
}
#endif
