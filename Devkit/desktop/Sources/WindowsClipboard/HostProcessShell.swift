#if os(Windows) && LOOM_PLATFORM_SERVICES
import CLoomHost
import Foundation
import PlatformServices
import WinSDK

private enum HostProcessText {
    private static let lock = NSLock()
    fileprivate static var found: String?

    static func read(_ ask: () -> Void) -> String? {
        lock.withLock {
            found = nil
            ask()
            return found
        }
    }
}

final class HostRunningApplication: PlatformRunningApplication {
    private let process: LoomProcess

    init?(_ process: LoomProcess) {
        guard process.process != 0 else { return nil }
        self.process = process
    }

    var localizedName: String? { HostProcessText.read { loom_process_name(process) { HostProcessText.found = String(cString: $0) } } }
    var bundleIdentifier: String? { HostProcessText.read { loom_process_app(process) { HostProcessText.found = String(cString: $0) } } }
    var isCurrent: Bool { process.process == GetCurrentProcessId() }
    var isTerminated: Bool { !loom_process_running(process) }
    var canActivate: Bool { loom_process_can_activate(process) }
    func activate() { loom_process_activate(process) }
}
#endif
