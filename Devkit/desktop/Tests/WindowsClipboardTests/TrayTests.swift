#if LOOM_PLATFORM_SERVICES
import Foundation
import PlatformServices
import PlatformWindows
import XCTest
#if os(Windows)
import WinSDK
#endif
@testable import WindowsClipboard

final class FakeTray: TrayOwner {
    struct Call: Equatable {
        let id: UInt32
        let icon: String?
        let tooltip: String
        let entries: [TrayEntry]
    }

    var hosted = true
    var accepts = true
    var added: [Call] = []
    var modified: [Call] = []
    var removed: [UInt32] = []
    var handlers: [Int: (TrayNotice) -> Void] = [:]
    var cancelled = 0
    var observers = 0

    func observe(_ handler: @escaping (TrayNotice) -> Void) -> PlatformObservation? {
        guard hosted else { return nil }
        observers += 1
        let id = observers
        handlers[id] = handler
        return PlatformBlockObservation { [weak self] in
            self?.cancelled += 1
            self?.handlers[id] = nil
        }
    }

    func add(id: UInt32, icon: String?, tooltip: String, entries: [TrayEntry]) -> Bool {
        added.append(Call(id: id, icon: icon, tooltip: tooltip, entries: entries))
        return accepts
    }

    func modify(id: UInt32, icon: String?, tooltip: String, entries: [TrayEntry]) -> Bool {
        modified.append(Call(id: id, icon: icon, tooltip: tooltip, entries: entries))
        return accepts
    }

    func remove(id: UInt32) { removed.append(id) }

    func send(_ notice: TrayNotice) { handlers.values.forEach { $0(notice) } }
}

final class TrayTests: XCTestCase {
    private func menu() -> [PlatformStatusMenuItem] {
        [
            PlatformStatusMenuItem(id: "open", title: "Open"),
            .separator(id: "line"),
            PlatformStatusMenuItem(id: "mute", title: "Mute", isChecked: true, children: [PlatformStatusMenuItem(id: "hour", title: "1 hour")]),
            PlatformStatusMenuItem(id: "quit", title: "Quit", isEnabled: false),
        ]
    }

    func testTheMenuIsFlattenedInOrderWithItsCommands() {
        let owner = FakeTray()
        let tray = WindowsTray(owner: owner)
        tray.add(WindowsTrayIconDescriptor(id: 3, title: "Loom", iconName: "tray.png", isTemplate: false, tooltip: "Loom", menu: menu(),
                                           commands: [WindowsTrayMenuCommand(commandID: 10, itemID: "open"), WindowsTrayMenuCommand(commandID: 11, itemID: "mute"),
                                                      WindowsTrayMenuCommand(commandID: 12, itemID: "hour")])) { _ in }
        XCTAssertEqual(owner.added, [FakeTray.Call(id: 3, icon: "tray.png", tooltip: "Loom", entries: [
            TrayEntry(depth: 0, command: 10, flags: 0, title: "Open"),
            TrayEntry(depth: 0, command: 0, flags: TrayEntry.separator, title: ""),
            TrayEntry(depth: 0, command: 11, flags: TrayEntry.checked, title: "Mute"),
            TrayEntry(depth: 1, command: 12, flags: 0, title: "1 hour"),
            TrayEntry(depth: 0, command: 0, flags: TrayEntry.disabled, title: "Quit"),
        ])])
    }

    func testAnItemIsRegisteredChangedAndRemovedThroughTheOwner() {
        let owner = FakeTray()
        let item = WindowsStatusItem(transport: WindowsTray(owner: owner), id: 4, title: "Loom", icon: PlatformStatusIcon(name: "a.png"), tooltip: "one", menu: menu())
        XCTAssertTrue(item.isAvailable)
        XCTAssertEqual(owner.added.map(\.id), [4])
        item.setTooltip("two")
        item.setIcon(PlatformStatusIcon(name: "b.png"))
        XCTAssertEqual(owner.modified.map(\.tooltip), ["two", "two"])
        XCTAssertEqual(owner.modified.last?.icon, "b.png")
        item.setMenu([])
        XCTAssertEqual(owner.modified.last?.entries, [])
        item.remove()
        item.remove()
        XCTAssertEqual(owner.removed, [4])
        item.setTooltip("late")
        XCTAssertEqual(owner.modified.count, 3)
    }

    func testEventsReachOnlyTheItemThatOwnsTheIcon() {
        let owner = FakeTray()
        let first = WindowsStatusItem(transport: WindowsTray(owner: owner), id: 1, title: "A", menu: menu())
        let second = WindowsStatusItem(transport: WindowsTray(owner: owner), id: 2, title: "B", menu: menu())
        var log: [String] = []
        first.onActivate = { log.append("first activate") }
        second.onActivate = { log.append("second activate") }
        first.onSecondaryActivate = { log.append("first secondary") }
        first.onMenuAction = { log.append("first " + $0) }
        second.onMenuAction = { log.append("second " + $0) }
        owner.send(.activated(2))
        owner.send(.secondary(1))
        owner.send(.secondary(9))
        let command = owner.added[0].entries[0].command
        owner.send(.command(1, command))
        owner.send(.command(2, 999))
        XCTAssertEqual(log, ["second activate", "first secondary", "first open"])
        first.remove()
        owner.send(.activated(1))
        XCTAssertEqual(log.count, 3)
        second.remove()
    }

    func testTheShellComingBackRegistersTheIconAgain() {
        let owner = FakeTray()
        let item = WindowsStatusItem(transport: WindowsTray(owner: owner), id: 1, title: "Loom", tooltip: "Loom")
        owner.send(.shellLost)
        XCTAssertFalse(item.isAvailable)
        owner.send(.taskbarCreated)
        XCTAssertEqual(owner.added.count, 2)
        XCTAssertTrue(item.isAvailable)
        item.remove()
    }

    func testTheShellRefusingTheIconLeavesTheItemUnavailable() {
        let owner = FakeTray()
        owner.accepts = false
        let item = WindowsStatusItem(transport: WindowsTray(owner: owner), id: 1, title: "Loom")
        XCTAssertFalse(item.isAvailable)
        var activated = 0
        item.onActivate = { activated += 1 }
        owner.send(.activated(1))
        XCTAssertEqual(activated, 0)
        owner.accepts = true
        owner.send(.taskbarCreated)
        XCTAssertTrue(item.isAvailable)
        owner.send(.activated(1))
        XCTAssertEqual(activated, 1)
        item.remove()
    }

    func testIdsAboveWhatTheShellReportsAreRefused() {
        let owner = FakeTray()
        let item = WindowsStatusItem(transport: WindowsTray(owner: owner), id: WindowsTray.maxID + 1, title: "Loom")
        XCTAssertFalse(item.isAvailable)
        XCTAssertTrue(owner.added.isEmpty)
    }

    func testTheApplicationMakesStatusItemsAndLeavesTheRestToTheBase() throws {
        let saved = Platform.current
        defer { Platform.install(saved) }
        let owner = FakeTray()
        let platform = WindowsPlatform(FakeOwner(), tray: owner)
        let item = try XCTUnwrap(platform.application.makeStatusItem())
        XCTAssertTrue(item is WindowsStatusItem)
        let other = try XCTUnwrap(platform.application.makeStatusItem())
        XCTAssertEqual(owner.added.map(\.id), [1, 2])
        item.remove()
        other.remove()
        XCTAssertEqual(owner.removed, [1, 2])
        XCTAssertEqual(platform.application.isRunning, saved.application.isRunning)
        XCTAssertEqual(platform.application.deviceModelName, saved.application.deviceModelName)
        XCTAssertEqual(platform.application.isRightToLeft, saved.application.isRightToLeft)
    }

    func testWithoutATrayHostThereIsNoStatusItem() {
        let owner = FakeTray()
        owner.hosted = false
        XCTAssertNil(StatusItems(owner: owner, title: "Loom").make())
        XCTAssertTrue(owner.added.isEmpty)
    }

    func testWithoutATrayOwnerTheBaseApplicationStaysInstalled() {
        let saved = Platform.current
        XCTAssertTrue(WindowsPlatform(FakeOwner()).application === saved.application)
    }

    func testDroppingATransportTakesItsIconsAway() {
        let owner = FakeTray()
        var tray: WindowsTray? = WindowsTray(owner: owner)
        tray?.add(WindowsTrayIconDescriptor(id: 5, title: "Loom", iconName: nil, isTemplate: false, tooltip: "", menu: [], commands: [])) { _ in }
        tray = nil
        XCTAssertEqual(owner.removed, [5])
        XCTAssertEqual(owner.cancelled, 1)
    }

    #if os(Windows)
    func testSystemTray() throws {
        try XCTSkipUnless(ProcessInfo.processInfo.environment["LOOM_TRAY_SMOKE"] == "1")
        let picture = URL(fileURLWithPath: #filePath).deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
            .appendingPathComponent("media/fixtures/sample.png").path
        let tray = WindowsTray(owner: NativeTray.shared)
        var events: [WindowsTrayEvent] = []
        let observation = tray.observe { event in
            XCTAssertTrue(Thread.isMainThread)
            events.append(event)
        }
        @discardableResult func post(_ message: UINT, _ wParam: WPARAM, _ lParam: LPARAM, waiting: TimeInterval = 0.5) -> Bool {
            let window = "LoomTrayHost".withCString(encodedAs: UTF16.self) { FindWindowW($0, nil) }
            XCTAssertNotNil(window)
            let posted = PostMessageW(window, message, wParam, lParam)
            RunLoop.main.run(until: Date(timeIntervalSinceNow: waiting))
            return posted
        }
        var reply: Bool?
        let descriptor = WindowsTrayIconDescriptor(id: 4242, title: "Loom smoke", iconName: nil, isTemplate: false, tooltip: "Loom tray smoke test",
                                                   menu: menu(), commands: [WindowsTrayMenuCommand(commandID: 1, itemID: "open")])
        tray.add(descriptor) { reply = $0 }
        XCTAssertEqual(reply, true)
        RunLoop.main.run(until: Date(timeIntervalSinceNow: 0.5))
        let icon = LPARAM(4242 << 16), callback = UINT(WM_APP)
        post(callback, 0, icon | 0x400)
        post(callback, 0, icon | LPARAM(WM_MBUTTONUP))
        post(callback, WPARAM(300 << 16 | 300), icon | LPARAM(WM_CONTEXTMENU))
        post(UINT(WM_KEYDOWN), WPARAM(VK_DOWN), 0)
        post(UINT(WM_KEYDOWN), WPARAM(VK_RETURN), 0)
        XCTAssertEqual(events, [.activated, .secondaryActivated, .menuCommand(1)])
        var updates = 0
        let busy = tray.observe { _ in
            tray.modify(descriptor)
            updates += 1
        }
        for _ in 0..<50 {
            XCTAssertTrue(post(callback, 0, icon | LPARAM(WM_MBUTTONUP), waiting: 0))
            tray.modify(descriptor)
        }
        RunLoop.main.run(until: Date(timeIntervalSinceNow: 0.5))
        XCTAssertEqual(updates, 50)
        busy.cancel()
        observation.cancel()
        tray.modify(WindowsTrayIconDescriptor(id: 4242, title: "Loom smoke", iconName: picture, isTemplate: false, tooltip: "Changed", menu: [], commands: []))
        Thread.sleep(forTimeInterval: 1.5)
        tray.modify(WindowsTrayIconDescriptor(id: 4242, title: "Loom smoke", iconName: nil, isTemplate: false, tooltip: String(repeating: "я", count: 300), menu: menu(), commands: []))
        Thread.sleep(forTimeInterval: 1.5)
        tray.remove(id: 4242)
        var again: Bool?
        tray.add(WindowsTrayIconDescriptor(id: 70000, title: "", iconName: nil, isTemplate: false, tooltip: "", menu: [], commands: [])) { again = $0 }
        XCTAssertEqual(again, false)
    }
    #endif
}
#endif
