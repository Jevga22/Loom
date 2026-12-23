import Foundation
import PlatformLinux
import PlatformServices

final class HostApplication: PlatformApplication {
    private let base: PlatformApplication
    private let status: StatusNotifierBus?
    private let launcher: LinuxLauncherBadge?
    private let displayAwake: PortalDisplayAwake?
    private let appearance: PortalAppearance?

    init(base: PlatformApplication, status: StatusNotifierBus?, portal: PortalInhibitBus?, launcher: LinuxLauncherBadge?, appearance: PortalAppearance?) {
        self.base = base
        self.status = status
        self.launcher = launcher
        self.appearance = appearance
        displayAwake = portal.map { PortalDisplayAwake(bus: $0) }
        launcher?.update(base.dockBadgeLabel)
    }

    func makeStatusItem() -> PlatformStatusItem? {
        status.map { LinuxStatusItem(bus: $0, id: "telegram", title: "Telegram") } ?? base.makeStatusItem()
    }

    func keepDisplayAwake(reason: String) -> PlatformObservation? {
        displayAwake?.request(reason: reason) ?? base.keepDisplayAwake(reason: reason)
    }

    var isRunning: Bool { base.isRunning }
    var isRightToLeft: Bool { base.isRightToLeft }
    var isVisible: Bool { base.isVisible }
    var isActive: Bool { base.isActive }
    var isHidden: Bool { base.isHidden }
    var keyWindow: AnyObject? { base.keyWindow }
    var activeWindowColorSpace: PlatformColorSpace? { base.activeWindowColorSpace }
    var deviceModelName: String { base.deviceModelName }
    var effectiveAppearance: PlatformAppearance { appearance?.effectiveAppearance ?? base.effectiveAppearance }
    var accentColor: PlatformDeviceRGBA? { appearance.map(\.platformAccentColor) ?? base.accentColor }
    var signingCertificateDigest: String? { base.signingCertificateDigest }
    var delegate: AnyObject? {
        get { base.delegate }
        set { base.delegate = newValue }
    }
    var icon: PlatformApplicationIcon? {
        get { base.icon }
        set { base.icon = newValue }
    }
    var dockBadgeLabel: String? {
        get { base.dockBadgeLabel }
        set {
            base.dockBadgeLabel = newValue
            launcher?.update(newValue)
        }
    }

    func restrictImageFormats(to types: [String]) -> Bool { base.restrictImageFormats(to: types) }
    func competingWindow(excluding window: AnyObject?) -> PlatformWindow? { base.competingWindow(excluding: window) }
    func runModal(for window: AnyObject) -> Int { base.runModal(for: window) }
    func stopModal(code: Int?) { base.stopModal(code: code) }
    func abortModal() { base.abortModal() }
    func sendAction(named name: String, from sender: AnyObject?) -> Bool { base.sendAction(named: name, from: sender) }
    func setActivationPolicy(_ policy: PlatformActivationPolicy) { base.setActivationPolicy(policy) }
    func run() { base.run() }
    func notification(_ event: PlatformApplicationEvent) -> Notification.Name { base.notification(event) }
    func observeAppearance(_ handler: @escaping () -> Void) -> PlatformObservation { appearance?.observeAppearance(handler) ?? base.observeAppearance(handler) }
    func windowState(_ window: AnyObject) -> PlatformWindowState { base.windowState(window) }
    func windowHit(at screenPoint: CGPoint) -> PlatformWindowHit? { base.windowHit(at: screenPoint) }
    func observeWindow(_ window: AnyObject, _ events: [PlatformWindowEvent], _ handler: @escaping (PlatformWindowEvent) -> Void) -> PlatformObservation {
        base.observeWindow(window, events, handler)
    }
    func activate(ignoringOtherApps: Bool) { base.activate(ignoringOtherApps: ignoringOtherApps) }
    func activateCooperatively() { base.activateCooperatively() }
    func hide() { base.hide() }
    func terminate() { base.terminate() }
    func relaunchAfterExit() throws { try base.relaunchAfterExit() }
    func requestUserAttention(_ request: PlatformAttentionRequest) -> Int { base.requestUserAttention(request) }
    func systemColor(_ color: PlatformSystemColor, appearance: PlatformAppearance?) -> PlatformColor { base.systemColor(color, appearance: appearance ?? effectiveAppearance) }
    func hasWindow(named name: String) -> Bool { base.hasWindow(named: name) }
    func showDefinition(_ text: String, at pointInWindow: CGPoint, in window: AnyObject) { base.showDefinition(text, at: pointInWindow, in: window) }
    func openWindow(showing content: AnyObject, title: String, size: CGSize, onClose: @escaping () -> Void) -> PlatformContentWindow? {
        base.openWindow(showing: content, title: title, size: size, onClose: onClose)
    }
}
