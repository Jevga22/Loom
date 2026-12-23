#if LOOM_PLATFORM_SERVICES
import Foundation
import PlatformServices
import PlatformWindows

struct TrayEntry: Equatable {
    static let checked: UInt32 = 1
    static let disabled: UInt32 = 2
    static let separator: UInt32 = 4

    let depth: UInt32
    let command: UInt32
    let flags: UInt32
    let title: String
}

enum TrayNotice: Equatable {
    case activated(UInt32)
    case secondary(UInt32)
    case command(UInt32, UInt32)
    case taskbarCreated
    case shellLost
}

protocol TrayOwner: AnyObject {
    func observe(_ handler: @escaping (TrayNotice) -> Void) -> PlatformObservation?
    func add(id: UInt32, icon: String?, tooltip: String, entries: [TrayEntry]) -> Bool
    func modify(id: UInt32, icon: String?, tooltip: String, entries: [TrayEntry]) -> Bool
    func remove(id: UInt32)
}

final class WindowsTray: WindowsTrayTransport {
    static let maxID: UInt32 = 0xFFFF

    private let owner: TrayOwner
    private let lock = NSLock()
    private var handlers: [Int: (WindowsTrayEvent) -> Void] = [:]
    private var lastHandler = 0
    private var owned = Set<UInt32>()
    private var listening: PlatformObservation?

    var isListening: Bool { lock.withLock { listening != nil } }

    init(owner: TrayOwner) {
        self.owner = owner
    }

    deinit {
        for id in lock.withLock({ owned }) { owner.remove(id: id) }
        listening?.cancel()
    }

    func add(_ item: WindowsTrayIconDescriptor, reply: @escaping (Bool) -> Void) {
        guard item.id <= WindowsTray.maxID, listen() else { return reply(false) }
        lock.withLock { _ = owned.insert(item.id) }
        let accepted = owner.add(id: item.id, icon: item.iconName, tooltip: item.tooltip, entries: WindowsTray.entries(item.menu, commands: item.commands))
        if !accepted { lock.withLock { _ = owned.remove(item.id) } }
        reply(accepted)
    }

    func modify(_ item: WindowsTrayIconDescriptor) {
        guard lock.withLock({ owned.contains(item.id) }) else { return }
        _ = owner.modify(id: item.id, icon: item.iconName, tooltip: item.tooltip, entries: WindowsTray.entries(item.menu, commands: item.commands))
    }

    func remove(id: UInt32) {
        guard lock.withLock({ owned.remove(id) != nil }) else { return }
        owner.remove(id: id)
    }

    func observe(_ handler: @escaping (WindowsTrayEvent) -> Void) -> PlatformObservation {
        let id = lock.withLock {
            lastHandler += 1
            handlers[lastHandler] = handler
            return lastHandler
        }
        return PlatformBlockObservation { [weak self] in self?.lock.withLock { self?.handlers[id] = nil } }
    }

    static func entries(_ menu: [PlatformStatusMenuItem], commands: [WindowsTrayMenuCommand]) -> [TrayEntry] {
        var byItem: [String: UInt32] = [:]
        for command in commands where byItem[command.itemID] == nil { byItem[command.itemID] = command.commandID }
        var entries: [TrayEntry] = []
        func visit(_ items: [PlatformStatusMenuItem], depth: UInt32) {
            for item in items {
                var flags = item.isSeparator ? TrayEntry.separator : 0
                if item.isChecked, !item.isSeparator { flags |= TrayEntry.checked }
                if !item.isEnabled, !item.isSeparator { flags |= TrayEntry.disabled }
                entries.append(TrayEntry(depth: depth, command: item.isSeparator ? 0 : byItem[item.id] ?? 0, flags: flags, title: item.title))
                visit(item.children, depth: depth + 1)
            }
        }
        visit(menu, depth: 0)
        return entries
    }

    private func listen() -> Bool {
        lock.lock()
        defer { lock.unlock() }
        if listening != nil { return true }
        listening = owner.observe { [weak self] notice in self?.receive(notice) }
        return listening != nil
    }

    private func receive(_ notice: TrayNotice) {
        let event: WindowsTrayEvent
        switch notice {
        case let .activated(id):
            guard lock.withLock({ owned.contains(id) }) else { return }
            event = .activated
        case let .secondary(id):
            guard lock.withLock({ owned.contains(id) }) else { return }
            event = .secondaryActivated
        case let .command(id, command):
            guard lock.withLock({ owned.contains(id) }) else { return }
            event = .menuCommand(command)
        case .taskbarCreated:
            event = .taskbarCreated
        case .shellLost:
            event = .shellLost
        }
        for handler in lock.withLock({ Array(handlers.values) }) { handler(event) }
    }
}

final class WindowsHostApplication: PlatformApplication {
    private let base: PlatformApplication
    private let make: () -> PlatformStatusItem?
    private let appearance: WindowsAppearanceCenter?
    private let taskbar: Taskbar?

    init(base: PlatformApplication, makeStatusItem: (() -> PlatformStatusItem?)?, appearance: WindowsAppearanceCenter?, taskbar: Taskbar?) {
        self.base = base
        self.appearance = appearance
        self.taskbar = taskbar
        make = makeStatusItem ?? base.makeStatusItem
        taskbar?.badge.update(base.dockBadgeLabel)
    }

    func makeStatusItem() -> PlatformStatusItem? { make() }

    var isRunning: Bool { base.isRunning }
    var isRightToLeft: Bool { base.isRightToLeft }
    var delegate: AnyObject? {
        get { base.delegate }
        set { base.delegate = newValue }
    }
    func competingWindow(excluding window: AnyObject?) -> PlatformWindow? { base.competingWindow(excluding: window) }
    @discardableResult func runModal(for window: AnyObject) -> Int { base.runModal(for: window) }
    func stopModal(code: Int?) { base.stopModal(code: code) }
    func abortModal() { base.abortModal() }
    @discardableResult func sendAction(named name: String, from sender: AnyObject?) -> Bool { base.sendAction(named: name, from: sender) }
    var isVisible: Bool { base.isVisible }
    var icon: PlatformApplicationIcon? {
        get { base.icon }
        set { base.icon = newValue }
    }
    func setActivationPolicy(_ policy: PlatformActivationPolicy) { base.setActivationPolicy(policy) }
    func run() { base.run() }
    func notification(_ event: PlatformApplicationEvent) -> Notification.Name { base.notification(event) }
    func observeAppearance(_ handler: @escaping () -> Void) -> PlatformObservation { appearance?.observeAppearance(handler) ?? base.observeAppearance(handler) }
    func windowState(_ window: AnyObject) -> PlatformWindowState { base.windowState(window) }
    func windowHit(at screenPoint: CGPoint) -> PlatformWindowHit? { base.windowHit(at: screenPoint) }
    func observeWindow(_ window: AnyObject, _ events: [PlatformWindowEvent], _ handler: @escaping (PlatformWindowEvent) -> Void) -> PlatformObservation {
        base.observeWindow(window, events, handler)
    }
    var isActive: Bool { base.isActive }
    var isHidden: Bool { base.isHidden }
    var keyWindow: AnyObject? { base.keyWindow }
    func activate(ignoringOtherApps: Bool) { base.activate(ignoringOtherApps: ignoringOtherApps) }
    func activateCooperatively() { base.activateCooperatively() }
    func hide() { base.hide() }
    func terminate() { base.terminate() }
    func relaunchAfterExit() throws { try base.relaunchAfterExit() }
    var deviceModelName: String { base.deviceModelName }
    var dockBadgeLabel: String? {
        get { base.dockBadgeLabel }
        set {
            base.dockBadgeLabel = newValue
            taskbar?.badge.update(newValue)
        }
    }
    @discardableResult func requestUserAttention(_ request: PlatformAttentionRequest) -> Int {
        taskbar?.flash(request == .critical ? .untilForeground : .times(3))
        return base.requestUserAttention(request)
    }
    var effectiveAppearance: PlatformAppearance { appearance?.effectiveAppearance ?? base.effectiveAppearance }
    var accentColor: PlatformDeviceRGBA? { appearance.map(\.accentColor) ?? base.accentColor }
    func keepDisplayAwake(reason: String) -> PlatformObservation? { base.keepDisplayAwake(reason: reason) }
    func systemColor(_ color: PlatformSystemColor, appearance: PlatformAppearance?) -> PlatformColor { base.systemColor(color, appearance: appearance) }
    func hasWindow(named name: String) -> Bool { base.hasWindow(named: name) }
    var signingCertificateDigest: String? { base.signingCertificateDigest }
    var activeWindowColorSpace: PlatformColorSpace? { base.activeWindowColorSpace }
    func restrictImageFormats(to types: [String]) -> Bool { base.restrictImageFormats(to: types) }
    func showDefinition(_ text: String, at pointInWindow: CGPoint, in window: AnyObject) { base.showDefinition(text, at: pointInWindow, in: window) }
    func openWindow(showing content: AnyObject, title: String, size: CGSize, onClose: @escaping () -> Void) -> PlatformContentWindow? {
        base.openWindow(showing: content, title: title, size: size, onClose: onClose)
    }
}

final class StatusItems {
    private let lock = NSLock()
    private let owner: TrayOwner
    private let title: String
    private var next: UInt32 = 1

    init(owner: TrayOwner, title: String) {
        self.owner = owner
        self.title = title
    }

    func make() -> PlatformStatusItem? {
        let id = lock.withLock { () -> UInt32? in
            guard next <= WindowsTray.maxID else { return nil }
            defer { next += 1 }
            return next
        }
        return id.flatMap { id in
            let transport = WindowsTray(owner: owner)
            let item = WindowsStatusItem(transport: transport, id: id, title: title)
            return transport.isListening ? item : nil
        }
    }
}
#endif
