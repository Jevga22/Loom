#if LOOM_PLATFORM_SERVICES
import CLoomHost
import Foundation
import HostInput
import PlatformServices
import PlatformWindows

struct HostWindowControl {
    var observe: (@escaping (UInt64, Bool, Bool, Bool) -> Void, @escaping () -> Void) -> Void = { changed, ending in
        #if os(Windows)
        (WindowsHostApplication.changed, WindowsHostApplication.ending) = (changed, ending)
        loom_window_observe({ WindowsHostApplication.changed?($0, $1, $2, $3) }, { WindowsHostApplication.ending?() })
        #endif
    }
    var badge: (Int32) -> Void = { count in
        #if os(Windows)
        _ = loom_taskbar_badge(UInt32(count), count == 0 ? "" : WindowsPlatform.describeUnread(count))
        #endif
    }
    var flash: (UInt32) -> Void = { times in
        #if os(Windows)
        loom_taskbar_flash(times)
        #endif
    }
    var activate: () -> Void = loom_host_activate_main
    var hide: () -> Void = loom_host_hide
    var quit: () -> Void = {
        loom_host_quit()
        loom_host_signal()
    }
    var icon: (PlatformApplicationIcon?) -> Void = HostWindowIcon.show
}

final class WindowsHostApplication: WindowsApplicationHost, DesktopWindowWatchHost {
    fileprivate static var changed: ((UInt64, Bool, Bool, Bool) -> Void)?
    fileprivate static var ending: (() -> Void)?

    private final class Window: WindowsParentWindow {
        let watch = DesktopWindowWatch(initial: .init(focused: false, shown: false, scale: 1))
        var windowHandle: UInt64 = 0

        func observeClose(_ handler: @escaping () -> Void) -> PlatformObservation {
            let observation = watch.observe([.close]) { _ in handler() }
            return PlatformBlockObservation { Thread.isMainThread ? observation.cancel() : DispatchQueue.main.async(execute: observation.cancel) }
        }
    }

    private let base: PlatformApplication
    private let make: () -> PlatformStatusItem?
    private let appearance: WindowsAppearanceCenter?
    private let control: HostWindowControl
    private var loop: (() -> Void)?
    private var window: Window?
    private weak var application: WindowsApplication?
    private var isHiding = false

    init(base: PlatformApplication, makeStatusItem: (() -> PlatformStatusItem?)?, appearance: WindowsAppearanceCenter?, control: HostWindowControl = HostWindowControl()) {
        self.base = base
        self.appearance = appearance
        self.control = control
        make = makeStatusItem ?? base.makeStatusItem
        showBadge()
    }

    func run(_ application: WindowsApplication, _ loop: @escaping () -> Bool) -> Bool {
        var finished = false
        self.loop = { finished = loop() }
        application.run()
        self.loop = nil
        return finished
    }

    func run(_ application: WindowsApplication) {
        self.application = application
        control.observe({ [weak self] in self?.follow($0, active: $1, visible: $2, minimized: $3) }, { [weak self] in self?.application?.sessionWillEnd() })
        loop?()
        self.application = nil
        window = nil
    }

    private func follow(_ handle: UInt64, active: Bool, visible: Bool, minimized: Bool) {
        guard let application else { return }
        let was = window?.watch.state ?? PlatformWindowState()
        if visible, !was.isVisible { isHiding = false }
        if handle == 0 {
            window?.watch.close()
            window = nil
        } else {
            let window = window ?? Window()
            self.window = window
            window.windowHandle = handle
            window.watch.update(.init(focused: active, shown: true, minimized: minimized, occluded: !visible, scale: 1))
        }
        application.update(active: active, hidden: isHiding && !visible)
        if was.isVisible != visible { application.occlusionChanged() }
        loom_host_signal()
    }

    func activate(force: Bool) -> Bool {
        if application?.isVisible == true { isHiding = false }
        control.activate()
        return window != nil
    }
    func hide() {
        isHiding = true
        control.hide()
        if let state = window?.watch.state { application?.update(active: state.isKey, hidden: !state.isVisible) }
    }
    func quit() { control.quit() }
    func flashTaskbar(_ flash: WindowsTaskbarFlash) {
        if case let .times(count) = flash { control.flash(UInt32(count)) } else { control.flash(0) }
    }
    func setEnabled(_ enabled: Bool, for window: AnyObject) -> Bool { false }
    func focus(_ window: AnyObject) {}
    func lastUsed(of windows: [AnyObject]) -> AnyObject? { nil }

    var windows: [AnyObject] { window.map { [$0] } ?? [] }
    var activeWindowHandle: UInt64 { window?.windowHandle ?? 0 }
    func desktopWindowWatch(for window: AnyObject) -> DesktopWindowWatching? { window === self.window ? self.window?.watch : nil }

    func makeStatusItem() -> PlatformStatusItem? { make() }
    var effectiveAppearance: PlatformAppearance { appearance?.effectiveAppearance ?? base.effectiveAppearance }
    var accentColor: PlatformDeviceRGBA? { appearance.map(\.accentColor) ?? base.accentColor }
    func observeAppearance(_ handler: @escaping () -> Void) -> PlatformObservation { appearance?.observeAppearance(handler) ?? base.observeAppearance(handler) }

    var badge: String? {
        get { base.dockBadgeLabel }
        set {
            base.dockBadgeLabel = newValue
            showBadge()
        }
    }
    private func showBadge() { control.badge(max(0, base.dockBadgeLabel.flatMap { Int32($0) } ?? 0)) }
    var icon: PlatformApplicationIcon? {
        get { base.icon }
        set {
            base.icon = newValue
            control.icon(newValue)
        }
    }
    var isRightToLeft: Bool { base.isRightToLeft }
    var deviceModelName: String { base.deviceModelName }
    func dispatchModalEvent(for window: AnyObject) -> Bool { false }
    func sendAction(named name: String, from sender: AnyObject?) -> Bool { base.sendAction(named: name, from: sender) }
    func setActivationPolicy(_ policy: PlatformActivationPolicy) { base.setActivationPolicy(policy) }
    func windowHit(at point: CGPoint) -> PlatformWindowHit? { base.windowHit(at: point) }
    func competingWindow(excluding window: AnyObject?) -> PlatformWindow? { base.competingWindow(excluding: window) }
    func relaunchAfterExit() throws { try base.relaunchAfterExit() }
    func systemColor(_ color: PlatformSystemColor, appearance: PlatformAppearance) -> PlatformColor { base.systemColor(color, appearance: appearance) }
}
#endif
