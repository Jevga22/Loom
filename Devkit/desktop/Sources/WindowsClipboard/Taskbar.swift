#if LOOM_PLATFORM_SERVICES
import CLoomHost
import PlatformWindows

final class Taskbar {
    let badge: WindowsTaskbarBadge
    let flash: (WindowsTaskbarFlash) -> Void

    init(badge: WindowsTaskbarBadge, flash: @escaping (WindowsTaskbarFlash) -> Void) {
        self.badge = badge
        self.flash = flash
    }

    #if os(Windows)
    static func host(describeUnread: @escaping (Int32) -> String) -> Taskbar {
        let badge = WindowsTaskbarBadge(describeUnread: describeUnread) { overlay, completion in
            completion(loom_taskbar_badge(overlay?.text ?? "", overlay?.accessibilityDescription ?? ""))
        }
        return Taskbar(badge: badge) { flash in
            switch flash {
            case let .times(count): loom_taskbar_flash(UInt32(clamping: max(count, 1)))
            case .untilForeground: loom_taskbar_flash(0)
            }
        }
    }
    #endif
}
#endif
